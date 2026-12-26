//! The emulation detail's memory cards section and its scan modal: the
//! saves of the system's memory cards, grouped by card (collapsed at
//! first), Pick (the card files, then the scan), Detect (the scan of the
//! emulator's card folders), the scan modal, a group's Back up all and
//! Remove (with the confirmation), a save's menu (Export, Back up).
//!
//! The data is the main window's: `hydra_emulators::memcard::records::list`,
//! `emulation_saves::run_scan` (the same worker as the main window's scan
//! modal), `emulation_saves::export_save_into`, `backup_card` and
//! `hydra_emulators::emulation_saves::upload_save`.
//!
//! Test runs: Pick and Export take only paths inside `hydra-bp-fixtures`
//! (`file_explorer::pick`), Detect reads only `HYDRA_DEV_MEMCARD_DIR` there
//! (`memcard_dirs`); Back up,
//! Back up all (uploads) and Remove card (a removal from Hydra's list) only
//! log.
//!
//! Motion: the chevron's 90deg turn eases over 150ms (`ease`), the scan
//! bar's width over 180ms, a card backup's bar over 200ms (`ease`); the
//! scan modal and the confirmation are the shared Modal's.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{
    AnyElement, App, ElementTransform, FontWeight, ImageSource, IntoElement, ObjectFit,
    ParentElement, Rgba, SharedString, Styled, StyledImage, Window, div, img, linear_color_stop,
    linear_gradient, prelude::*, px, svg,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides, NavigationNodeState};
use hydra_emulators::memcard::{Console, records::SaveRecord, scan::Progress};

use super::detail::{bright, format_bytes, item, line, muted, settings_toast, soft};
use super::{EmulationState, system_label, with_state};
use crate::app::{tr, tr_count, tr_with};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::context_menu::{self, ContextMenu, ContextMenuItem};
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle, layer_portal};
use crate::big_picture::components::{exact, fx, outline, outline_around_border, toast};
use crate::big_picture::modals::emulation_restore;
use crate::big_picture::modals::file_explorer::{self, FileExplorerOptions, Many};
use crate::big_picture::motion::Tween;
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;

/// Pick and Auto-detect, there with or without saves.
const ACTIONS_REGION_ID: &str = "emulation-detail-memory-cards-actions";
/// The section's and the scan modal's focus ids.
pub const PICK_ID: &str = "emulation-detail-memory-cards-pick";
pub const DETECT_ID: &str = "emulation-detail-memory-cards-detect";
const REGION_ID: &str = "emulation-detail-memory-cards-region";
const SCAN_MODAL_REGION_ID: &str = "emulation-memcard-scan-modal-region";
const SCAN_MODAL_ACTIONS_REGION_ID: &str = "emulation-memcard-scan-modal-actions";
const SCAN_MODAL_CANCEL_BUTTON_ID: &str = "emulation-memcard-scan-modal-cancel";
const SCAN_MODAL_CONTINUE_BUTTON_ID: &str = "emulation-memcard-scan-modal-continue";

/// A focus id token: every character but `a-z0-9_-` (any case) becomes
/// "-" per UTF-16 unit, then lower case.
pub(super) fn token(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c.to_ascii_lowercase());
        } else {
            for _ in 0..c.len_utf16() {
                out.push('-');
            }
        }
    }
    out
}

/// A group's collapse button focus id.
pub fn collapse_id(card: &str) -> String {
    format!("emulation-memcard-group-{}", token(card))
}

/// A group's Back up all focus id.
fn backup_all_id(card: &str) -> String {
    format!("emulation-memcard-backup-all-{}", token(card))
}

/// A group's Remove focus id.
fn remove_card_id(card: &str) -> String {
    format!("emulation-memcard-remove-card-{}", token(card))
}

/// A save's menu button focus id.
fn menu_id(save: &SaveRecord) -> String {
    format!("emulation-memcard-menu-{}", token(&save.key()))
}

/// The scan modal's phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Scanning,
    Matching,
    Done,
    Error,
}

/// A scan's summary.
#[derive(Clone, Copy, Debug, Default)]
struct Summary {
    save_count: usize,
    matched: usize,
    unmatched: usize,
}

/// One scan modal (mounted while a scan is asked for).
struct Scan {
    run: u64,
    phase: Phase,
    processed: usize,
    total: usize,
    current: Option<String>,
    matched: usize,
    summary: Option<Summary>,
    error: Option<String>,
    cancel: Arc<AtomicBool>,
}

/// The section's state, reset when it mounts for another system (or the
/// detail closes).
#[derive(Default)]
pub struct State {
    /// The system the section is mounted for.
    system: Option<String>,
    /// Bumped per mount, so the chevrons' transitions start fresh.
    generation: u64,
    saves: Vec<SaveRecord>,
    collapsed: HashSet<String>,
    did_init_collapse: bool,
    /// The open menu: the save's key and where it opens.
    open_menu: Option<(String, (f32, f32))>,
    exporting_key: Option<String>,
    backing_up_key: Option<String>,
    /// The card to remove from Hydra's list: (card path, card label).
    forget_target: Option<(String, String)>,
    forget_motion: ModalMotion,
    scan: Option<Scan>,
    scan_motion: ModalMotion,
    runs: u64,
}

fn with(cx: &mut App, f: impl FnOnce(&mut State)) {
    with_state(cx, |state| f(&mut state.memcards));
}

fn console_of(system: &str) -> Option<Console> {
    Console::from_platform(system)
}

/// The section mounted for `system`: fresh state, then the saves load.
fn mount(system: String, cx: &mut App) {
    with(cx, |s| {
        let generation = s.generation + 1;
        *s = State {
            system: Some(system.clone()),
            generation,
            ..State::default()
        };
    });
    load(system, cx);
}

/// Loads the saves (PS1 or PS2 memory cards), then the first collapse
/// (every card collapsed the first time any is listed).
fn load(system: String, _cx: &mut App) {
    let Some(console) = console_of(&system) else {
        return;
    };
    let db = crate::app::db();
    crate::ui_thread::spawn(
        "bp-settings-memcards-list",
        move || hydra_emulators::memcard::records::list(&db, console),
        move |saves, cx| {
            with(cx, |s| {
                if s.system.as_deref() != Some(system.as_str()) {
                    return;
                }
                if !s.did_init_collapse && !saves.is_empty() {
                    s.did_init_collapse = true;
                    s.collapsed = saves.iter().map(|r| r.card_file_path.clone()).collect();
                }
                s.saves = saves;
            });
        },
    );
}

/// The detail closed: the section unmounts.
pub fn unmount(state: &mut EmulationState) {
    if let Some(scan) = state.memcards.scan.as_ref() {
        scan.cancel.store(true, Ordering::Relaxed);
    }
    let generation = state.memcards.generation;
    state.memcards = State {
        generation,
        ..State::default()
    };
}

/// A card and its saves, in the order the list has them (`groups`).
struct CardGroup<'a> {
    card: &'a str,
    label: &'a str,
    records: Vec<&'a SaveRecord>,
}

fn groups(saves: &[SaveRecord]) -> Vec<CardGroup<'_>> {
    let mut out: Vec<CardGroup> = Vec::new();
    for save in saves {
        match out.iter_mut().find(|g| g.card == save.card_file_path) {
            Some(group) => group.records.push(save),
            None => out.push(CardGroup {
                card: &save.card_file_path,
                label: &save.card_label,
                records: vec![save],
            }),
        }
    }
    out
}

fn toggle_card(card: String, cx: &mut App) {
    with(cx, |s| {
        if !s.collapsed.remove(&card) {
            s.collapsed.insert(card);
        }
    });
}

// ---- actions --------------------------------------------------------------

/// Pick: the card files (several at once, in the emulator's card folder
/// first), then the scan of those.
fn pick(system: String, cx: &mut App) {
    let Some(console) = console_of(&system) else {
        return;
    };
    let mut mounted = 0;
    with(cx, |s| mounted = s.generation);
    let opener = file_explorer::Opener::new(ACTIONS_REGION_ID);
    let wanted = move |cx: &mut App| {
        let mut same = false;
        with(cx, |s| same = s.generation == mounted);
        same && opener.is_there()
    };
    let options = FileExplorerOptions {
        title: exact("Pick memory cards"),
        subtitle: Some(tr_with(
            "big_picture.file_explorer_pick_cards",
            &[("system", system_label(&system).into())],
        )),
        many: Some(Many {
            label: |count| tr_count("big_picture.file_explorer_use_cards", count as f64, &[]),
            on_select: std::rc::Rc::new(move |files, cx| {
                let Some(first) = files.first().cloned() else {
                    return;
                };
                let system = system.clone();
                let files = files.into_iter().map(PathBuf::from).collect();
                let scan = move |cx: &mut App| open_scan(system, Some(files), cx);
                file_explorer::close_then(&first, scan, cx);
            }),
        }),
        ..Default::default()
    };
    emulation_restore::pick_cards(console, options, wanted, cx);
}

/// Opens the scan modal, which starts the scan: auto-detect or the picked
/// files.
fn open_scan(system: String, manual: Option<Vec<PathBuf>>, cx: &mut App) {
    let Some(console) = console_of(&system) else {
        return;
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let mut run = 0;
    with(cx, |s| {
        if let Some(old) = s.scan.take() {
            old.cancel.store(true, Ordering::Relaxed);
        }
        s.runs += 1;
        run = s.runs;
        s.scan = Some(Scan {
            run,
            phase: Phase::Scanning,
            processed: 0,
            total: 0,
            current: None,
            matched: 0,
            summary: None,
            error: None,
            cancel: cancel.clone(),
        });
        s.scan_motion.hide_now();
        s.scan_motion.set_visible(true, Instant::now());
    });
    crate::emulation_saves::run_scan(console, manual, cancel, move |progress, cx| {
        scan_progress(run, progress, cx)
    });
}

/// The scan's progress: the modal's counters.
fn scan_progress(run: u64, progress: Progress, cx: &mut App) {
    with(cx, |s| {
        let Some(scan) = s.scan.as_mut().filter(|scan| scan.run == run) else {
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
                unmatched,
                ..
            } => {
                scan.phase = Phase::Done;
                scan.summary = Some(Summary {
                    save_count,
                    matched,
                    unmatched,
                });
            }
            Progress::Error(message) => {
                scan.phase = Phase::Error;
                scan.error = Some(message);
            }
            Progress::Cancelled { .. } => {}
        }
    });
}

/// Closes the scan modal at once (no exit: nothing is drawn after it),
/// which cancels the scan, and reads the saves again: a finished scan has
/// stored them, whichever button closes it.
fn close_scan(cx: &mut App) {
    let mut system = None;
    with(cx, |s| {
        system = s.system.clone();
        if let Some(scan) = s.scan.take() {
            scan.cancel.store(true, Ordering::Relaxed);
        }
        s.scan_motion.hide_now();
    });
    if let Some(system) = system {
        load(system, cx);
    }
}

/// The scan done: closed, the toast.
fn complete_scan(cx: &mut App) {
    let mut done = None;
    with(cx, |s| done = s.scan.as_ref().and_then(|scan| scan.summary));
    let Some(summary) = done else {
        return;
    };
    close_scan(cx);
    let mut options = settings_toast();
    options.message = Some(format!(
        "{} matched, {} unmatched.",
        summary.matched, summary.unmatched
    ));
    toast::show_success("Memory card scan complete", options, cx);
}

/// Export: the folder, then the save written there under a free name and
/// the toast with where it went.
fn export(system: String, save: SaveRecord, cx: &mut App) {
    let Some(console) = console_of(&system) else {
        return;
    };
    let file = format!(
        "{}.{}",
        crate::emulation_saves::export_stem(&save),
        crate::emulation_saves::export_extension(console)
    );
    file_explorer::pick(
        FileExplorerOptions {
            title: exact("Export a save"),
            subtitle: Some(tr_with(
                "big_picture.file_explorer_export",
                &[("file", file.into())],
            )),
            initial_path: Some(crate::game::default_downloads_path()),
            select_directory: true,
            on_select: std::rc::Rc::new(move |folder, cx| {
                export_into(console, save.clone(), folder, cx)
            }),
            ..Default::default()
        },
        cx,
    );
}

fn export_into(console: Console, save: SaveRecord, folder: String, cx: &mut App) {
    use crate::emulation_saves::ExportError;
    let key = save.key();
    with(cx, |s| s.exporting_key = Some(key));
    crate::ui_thread::spawn(
        "bp-settings-memcards-export",
        move || {
            let result = crate::emulation_saves::export_save_into(
                console,
                &save,
                std::path::Path::new(&folder),
            );
            (folder, result)
        },
        move |(folder, result), cx| {
            with(cx, |s| s.exporting_key = None);
            match result {
                Ok(location) => {
                    file_explorer::close(&folder, cx);
                    let mut options = settings_toast();
                    options.message = Some(location);
                    toast::show_success("Save exported", options, cx);
                }
                Err(ExportError::Folder(error)) => {
                    log::warn!("big picture: memory card export refused: {error}");
                    let why = exact(&tr("settings.wine_prefix_folder_not_writable"));
                    file_explorer::refuse(&folder, why, cx);
                }
                Err(ExportError::Save(error)) => {
                    log::error!("big picture: memory card export failed: {error}");
                    file_explorer::close(&folder, cx);
                    toast::show_error("Failed to export save", settings_toast(), cx);
                }
            }
        },
    );
}

/// Back up a save (an upload: a test run only logs it).
fn backup(system: String, save: SaveRecord, cx: &mut App) {
    if hydra_core::test_mode::account_writes_blocked() {
        log::info!(
            "test mode: blocked the memory card backup of {} (an upload)",
            save.folder_name
        );
        return;
    }
    let key = save.key();
    with(cx, |s| s.backing_up_key = Some(key));
    let h = crate::emulation_saves::handles();
    crate::ui_thread::spawn(
        "bp-settings-memcards-backup",
        move || {
            hydra_emulators::emulation_saves::upload_save(
                &h.api,
                &h.db,
                crate::emulation_saves::http(),
                &system,
                &save.card_file_path,
                &save.folder_name,
            )
        },
        move |result, cx| {
            with(cx, |s| s.backing_up_key = None);
            match result {
                Ok(_) => toast::show_success("Cloud backup complete", settings_toast(), cx),
                Err(e) => {
                    log::error!("big picture: memory card backup failed: {e}");
                    toast::show_error("Cloud backup failed", settings_toast(), cx);
                }
            }
        },
    );
}

/// Back up all: every save of the card, with progress (the main window's
/// backup, shared progress). An upload: a test run only logs it.
fn backup_all(system: String, card: String, count: usize, cx: &mut App) {
    if hydra_core::test_mode::account_writes_blocked() {
        log::info!(
            "test mode: blocked the memory card backup of {card} ({count} saves, an upload)"
        );
        return;
    }
    crate::emulation_saves::backup_card(
        system,
        card,
        count,
        Some(Box::new(|uploaded, total, cx| {
            let mut options = settings_toast();
            options.message = Some(format!("{uploaded}/{total} saves uploaded."));
            toast::show_success("Cloud backup complete", options, cx);
        })),
        cx,
    );
}

fn set_forget_target(target: Option<(String, String)>, cx: &mut App) {
    with(cx, |s| {
        s.forget_motion
            .set_visible(target.is_some(), Instant::now());
        if target.is_some() {
            s.forget_target = target;
        }
    });
}

/// Remove card: the card's records dropped from Hydra's list (the file is
/// untouched), the saves read again, the toast. A removal: a test run only
/// logs it and closes the confirmation.
fn forget_card(cx: &mut App) {
    let mut target = None;
    let mut system = None;
    with(cx, |s| {
        target = s.forget_target.clone();
        system = s.system.clone();
    });
    let (Some((card, _)), Some(system)) = (target, system) else {
        return;
    };
    if hydra_core::test_mode::account_writes_blocked() {
        log::info!("test mode: blocked forgetting the memory card {card} (a removal)");
        set_forget_target(None, cx);
        return;
    }
    if let Some(console) = console_of(&system) {
        hydra_emulators::memcard::records::forget_card(&crate::app::db(), console, &card);
    }
    set_forget_target(None, cx);
    load(system, cx);
    toast::show_success("Memory card removed", settings_toast(), cx);
}

// ---- drawing --------------------------------------------------------------

thread_local! {
    /// The bars' width transitions (key -> tween of the fraction).
    static WIDTHS: RefCell<HashMap<String, Tween>> = RefCell::new(HashMap::new());
}

/// A fill fraction that eases toward `target` over `ms` (`ease`) when it
/// changes, from where it is.
fn eased_width(key: &str, target: f32, ms: f32, window: &mut Window) -> f32 {
    let now = Instant::now();
    WIDTHS.with(|w| {
        let mut w = w.borrow_mut();
        let tween = w
            .entry(key.to_string())
            .or_insert_with(|| Tween::new(target, ms, crate::theme::ease));
        if (tween.target() - target).abs() > f32::EPSILON {
            let from = tween.value(now);
            tween.animate(from, target, now);
        }
        if tween.running(now) {
            window.request_animation_frame();
        }
        tween.value(now)
    })
}

fn rgb(hex: u32) -> Rgba {
    theme::rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 1.)
}

pub(super) fn octicon(name: &str, size: f32, color: Rgba) -> AnyElement {
    svg()
        .path(crate::assets::icon(name))
        .pixel_exact()
        .size(px(size))
        .flex_none()
        .text_color(color)
        .into_any_element()
}

fn overrides(
    left: FocusOverrideTarget,
    right: FocusOverrideTarget,
    up: FocusOverrideTarget,
    down: Option<FocusOverrideTarget>,
) -> FocusOverrides {
    let mut o = FocusOverrides::new()
        .with(FocusDirection::Left, left)
        .with(FocusDirection::Right, right)
        .with(FocusDirection::Up, up);
    if let Some(down) = down {
        o = o.with(FocusDirection::Down, down);
    }
    o
}

/// The region's flag at 18px wide (its own height, 2px corners): the 32x18
/// flag resampled nearest.
fn flag(region: &str, window: &Window) -> Option<AnyElement> {
    let path = crate::emulation_saves::flag_path(region);
    let bytes = crate::assets::bytes(&path)?;
    let scale = window.scale_factor();
    let (w, h) = (18., 18. * 18. / 32.);
    let (dw, dh) = (
        (w * scale).round().max(1.) as u32,
        (h * scale).round().max(1.) as u32,
    );
    let key = format!("bp-memcard-flag:{region}:{dw}x{dh}");
    let picture = crate::big_picture::pages::library::art::art(&key, move |_| {
        let image = image::load_from_memory(bytes).ok()?;
        Some(image::imageops::resize(&image, dw, dh, image::imageops::FilterType::Nearest).into())
    });
    Some(
        div()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .rounded(px(2.))
            .overflow_hidden()
            .children(picture.image().map(|image| {
                img(ImageSource::Render(image))
                    .size_full()
                    .rounded(px(2.))
                    .object_fit(ObjectFit::Fill)
            }))
            .into_any_element(),
    )
}

/// The save's art (its library art, else its icon) covering 48x48, or the
/// question mark.
fn cover(save: &SaveRecord, window: &Window) -> AnyElement {
    let url = save.library_image_url.as_ref().or(save.icon_url.as_ref());
    let picture = url.and_then(|url| {
        crate::big_picture::components::vertical_game_card::cover_art(
            url,
            48.,
            48.,
            window.scale_factor(),
        )
        .image()
    });
    div()
        .flex_none()
        .size(px(48.))
        .rounded(px(6.))
        .overflow_hidden()
        .bg(rgb(0x050505))
        .map(|d| match (url, picture) {
            (Some(_), Some(image)) => d.child(
                img(ImageSource::Render(image))
                    .size_full()
                    .rounded(px(6.))
                    .object_fit(ObjectFit::Cover),
            ),
            // a picture still loading draws nothing
            (Some(_), None) => d,
            (None, _) => d.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(octicon("question-16", 20., muted())),
            ),
        })
        .into_any_element()
}

/// The section's dependencies from the detail.
pub struct Targets<'a> {
    /// The up target: the last ROM folder's remove button, or Add folder.
    pub up: &'a str,
    /// The down target: Rescan.
    pub down: &'a str,
}

/// The memory cards section.
pub fn render_section(
    state: &EmulationState,
    system: &str,
    width: f32,
    targets: Targets,
    window: &mut Window,
) -> AnyElement {
    let s = &state.memcards;
    if s.system.as_deref() != Some(system) {
        let system = system.to_string();
        window.on_next_frame(move |_, cx| mount(system, cx));
    }
    let ps1 = system == "ps1";
    let saves: &[SaveRecord] = if s.system.as_deref() == Some(system) {
        &s.saves
    } else {
        &[]
    };
    let groups = groups(saves);
    let subscribed = crate::services::library_sync::has_active_subscription();
    let first_group = groups
        .first()
        .map(|g| collapse_id(g.card))
        .unwrap_or_else(|| targets.down.to_string());

    let pick_button = Button::new(
        PICK_ID,
        tr(if ps1 {
            "settings.pick_memory_card_file_ps1"
        } else {
            "settings.pick_memory_card_file"
        }),
    )
    .variant(Variant::Secondary)
    .icon_asset("file-directory-14", 14.)
    .label_style(13., 20., muted())
    .navigation_overrides(overrides(
        FocusOverrideTarget::Block,
        item(DETECT_ID),
        item(targets.up),
        Some(item(&first_group)),
    ))
    .on_click({
        let system = system.to_string();
        Handler::new(move |_, cx| pick(system.clone(), cx))
    })
    .render(window);
    let detect_button = Button::new(
        DETECT_ID,
        tr(if saves.is_empty() {
            "settings.detect_memory_cards"
        } else {
            "settings.redetect_memory_cards"
        }),
    )
    .variant(Variant::Secondary)
    .label_style(13., 20., muted())
    .icon_asset("sync-13", 13.)
    .navigation_overrides(overrides(
        item(PICK_ID),
        FocusOverrideTarget::Block,
        item(targets.up),
        Some(item(&first_group)),
    ))
    .on_click({
        let system = system.to_string();
        Handler::new(move |_, cx| open_scan(system.clone(), None, cx))
    })
    .render(window);
    // the actions 16px apart
    let actions = Group::horizontal(ACTIONS_REGION_ID).generated().scope(|| {
        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(pick_button)
            .child(detect_button)
            .into_any_element()
    });
    let header = super::detail::section_header(
        tr("settings.memory_cards_section_title"),
        None,
        None,
        vec![actions],
    );

    let body = if saves.is_empty() {
        line(13.)
            .text_color(muted())
            .child(tr(if ps1 {
                "settings.no_memory_cards_ps1"
            } else {
                "settings.no_memory_cards"
            }))
            .into_any_element()
    } else {
        Group::vertical(REGION_ID).scope(|| {
            let rendered: Vec<AnyElement> = groups
                .iter()
                .enumerate()
                .map(|(index, group)| {
                    render_group(
                        s,
                        system,
                        &groups,
                        index,
                        group,
                        subscribed,
                        width,
                        targets.down,
                        window,
                    )
                })
                .collect();
            // the groups 16px apart
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(nav::elements::region_probe(REGION_ID))
                .children(rendered)
                .into_any_element()
        })
    };

    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(header)
        .child(body)
        .into_any_element()
}

/// One memory card group: the header (collapse, Back up all, Remove), a
/// backup's progress, the saves.
#[allow(clippy::too_many_arguments)]
fn render_group(
    s: &State,
    system: &str,
    groups: &[CardGroup],
    index: usize,
    group: &CardGroup,
    subscribed: bool,
    width: f32,
    down_target: &str,
    window: &mut Window,
) -> AnyElement {
    let card = group.card;
    let collapsed = s.collapsed.contains(card);
    let collapse = collapse_id(card);
    let backup_id = backup_all_id(card);
    let remove_id = remove_card_id(card);
    let previous = index.checked_sub(1).and_then(|i| groups.get(i));
    let next = groups.get(index + 1);
    let first_menu = group.records.first().map(|r| menu_id(r));
    let pointer = nav::pointer_events();
    let count = group.records.len();
    let (backing_up, total, done, progress_label, percent) =
        crate::emulation_saves::card_backup_progress(system, card, count);

    // the header items' down: the first save's menu when open, else the
    // next group's same item, else Rescan
    let down = |next_id: fn(&str) -> String| -> FocusOverrideTarget {
        match (&first_menu, next) {
            (Some(menu), _) if !collapsed => item(menu),
            (_, Some(next)) => item(&next_id(next.card)),
            _ => item(down_target),
        }
    };
    let up = |previous_id: fn(&str) -> String, first: &str| -> FocusOverrideTarget {
        match previous {
            Some(previous) => item(&previous_id(previous.card)),
            None => item(first),
        }
    };

    // the collapse button
    let turn = fx::level(
        &format!("memcard-chevron-{}-{collapse}", s.generation),
        !collapsed,
        150.,
        crate::theme::ease,
        window,
    );
    let collapse_visible = nav::is_focus_visible(&collapse);
    let collapse_button = FocusItem::new(collapse.clone())
        .label(if collapsed {
            tr("settings.expand_memory_card").to_string()
        } else {
            tr("settings.collapse_memory_card").to_string()
        })
        .navigation_overrides(overrides(
            FocusOverrideTarget::Block,
            item(if subscribed { &backup_id } else { &remove_id }),
            up(collapse_id, PICK_ID),
            Some(down(collapse_id)),
        ))
        .on_click({
            let card = card.to_string();
            Handler::new(move |_, cx| toggle_card(card.clone(), cx))
        })
        .wrap(
            div()
                .id(SharedString::from(collapse.clone()))
                .relative()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(8.))
                .py(px(4.))
                .rounded(px(4.))
                .when(pointer, |d| d.cursor_pointer())
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .transform(ElementTransform::rotate_degrees(90. * turn))
                        .child(octicon("chevron-right-16", 16., muted())),
                )
                .child(
                    line(12.)
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_weight(FontWeight::SEMIBOLD)
                        .letter_spacing(px(0.4))
                        .text_color(soft())
                        .child(group.label.to_uppercase()),
                )
                .child(
                    line(12.)
                        .flex_none()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(muted())
                        .child(tr_with(
                            if count == 1 {
                                "settings.memcard_group_count_one"
                            } else {
                                "settings.memcard_group_count_other"
                            },
                            &[("count", (count as i64).into())],
                        )),
                )
                .when(collapse_visible, |d| {
                    d.child(outline(1., 2., 4., theme::primary()))
                }),
        );

    // Back up all (with a subscription)
    let backup_button = subscribed.then(|| {
        let visible = nav::is_focus_visible(&backup_id);
        let lit = visible || (pointer && !backing_up && fx::hovered(&backup_id));
        let label = if backing_up {
            format!(
                "{} {}",
                tr("settings.cloud_backing_up"),
                tr_with(
                    "settings.setup_scan_count",
                    &[
                        ("processed", (done as i64).into()),
                        ("total", (total as i64).into()),
                    ],
                )
            )
        } else {
            tr("settings.cloud_backup_all").to_string()
        };
        let color = if lit { bright() } else { soft() };
        let mut focus = FocusItem::new(backup_id.clone())
            .label(label.clone())
            .navigation_overrides(overrides(
                item(&collapse),
                item(&remove_id),
                up(backup_all_id, DETECT_ID),
                Some(down(backup_all_id)),
            ));
        if backing_up {
            focus = focus.navigation_state(NavigationNodeState::Disabled);
        } else {
            let system = system.to_string();
            let card = card.to_string();
            focus = focus.on_click(Handler::new(move |_, cx| {
                backup_all(system.clone(), card.clone(), count, cx)
            }));
        }
        focus
            .wrap(
                fx::track_hover(div().id(SharedString::from(backup_id.clone())), &backup_id)
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .px(px(12.))
                    .py(px(6.))
                    .border_1()
                    .border_color(if lit { rgb(0x2a2a2a) } else { rgb(0x1c1c1c) })
                    .rounded(px(8.))
                    .text_color(color)
                    .when(backing_up, |d| d.opacity(0.5))
                    .when(pointer && !backing_up, |d| d.cursor_pointer())
                    .child(octicon("upload", 13., color))
                    .child(line(12.).child(label))
                    .when(visible, |d| {
                        d.child(outline_around_border(1., 2., 8., 1., theme::primary()))
                    }),
            )
            .into_any_element()
    });

    // Remove (the card from Hydra's list)
    let remove_button = Button::new(remove_id.clone(), tr("settings.remove"))
        .variant(Variant::Danger)
        .size(Size::Small)
        .icon_asset("trash-16", 16.)
        .ring_color(theme::primary())
        .navigation_overrides(overrides(
            item(if subscribed { &backup_id } else { &collapse }),
            FocusOverrideTarget::Block,
            up(remove_card_id, DETECT_ID),
            Some(down(remove_card_id)),
        ))
        .on_click({
            let target = (card.to_string(), group.label.to_string());
            Handler::new(move |_, cx| set_forget_target(Some(target.clone()), cx))
        })
        .render(window);

    let header = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(collapse_button)
        .children(backup_button)
        .child(remove_button);

    // a card backup's progress
    let progress = backing_up.then(|| {
        let fill = eased_width(
            &format!("memcard-backup-{card}"),
            percent / 100.,
            200.,
            window,
        );
        div()
            .mt(px(2.))
            .mb(px(4.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .h(px(5.))
                    .w_full()
                    .rounded(px(999.))
                    .bg(rgb(0x1c1c1c))
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(fill))
                            .rounded(px(999.))
                            .bg(bright()),
                    ),
            )
            .children(progress_label.map(|label| {
                line(12.)
                    .text_color(muted())
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(label)
            }))
    });

    // the saves: as many columns of 300px or more as fit, 8px gaps
    let grid = (!collapsed).then(|| {
        let columns = (((width + 8.) / 308.).floor() as usize).max(1);
        let column_width = (width - 8. * (columns - 1) as f32) / columns as f32;
        Group::grid(format!("emulation-memcard-grid-{}", token(card)))
            .generated()
            .scope(|| {
                let cards: Vec<AnyElement> = group
                    .records
                    .iter()
                    .enumerate()
                    .map(|(i, save)| {
                        render_card(
                            s,
                            system,
                            save,
                            i.checked_sub(1).and_then(|p| group.records.get(p).copied()),
                            group.records.get(i + 1).copied(),
                            &collapse,
                            subscribed,
                            column_width,
                            window,
                        )
                    })
                    .collect();
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(cards)
                    .into_any_element()
            })
    });

    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(header)
        .children(progress)
        .children(grid)
        .into_any_element()
}

/// One save card: the art, the title, the region and serial, the size and
/// blocks, the menu button and its menu.
#[allow(clippy::too_many_arguments)]
fn render_card(
    s: &State,
    system: &str,
    save: &SaveRecord,
    previous: Option<&SaveRecord>,
    next: Option<&SaveRecord>,
    collapse: &str,
    subscribed: bool,
    width: f32,
    window: &mut Window,
) -> AnyElement {
    let ps1 = system == "ps1";
    let key = save.key();
    let title = save.display_title().to_string();
    let menu = menu_id(save);
    let region = save
        .sku
        .as_deref()
        .and_then(hydra_emulators::discs::sku_region);
    let pointer = nav::pointer_events();
    let visible = nav::is_focus_visible(&menu);
    let lit = visible || (pointer && fx::hovered(&menu));
    let icon_color = if lit { bright() } else { muted() };
    let count_key = match (ps1, save.file_count == 1) {
        (true, true) => "settings.memcard_blocks_count_one",
        (true, false) => "settings.memcard_blocks_count_other",
        (false, true) => "settings.memcard_files_count_one",
        (false, false) => "settings.memcard_files_count_other",
    };
    let meta = format!(
        "{} \u{b7} {}",
        format_bytes(save.size_bytes),
        tr_with(count_key, &[("count", (save.file_count as i64).into())])
    );

    let open = {
        let key = key.clone();
        let menu = menu.clone();
        Handler::new(move |_, cx| {
            let position = nav::item_bounds(&menu)
                .map(|b| (f32::from(b.right()) - 8., f32::from(b.bottom()) + 8.))
                .unwrap_or((0., 0.));
            context_menu::opened();
            let key = key.clone();
            with(cx, |s| s.open_menu = Some((key, position)));
        })
    };
    let side = |save: Option<&SaveRecord>| match save {
        Some(save) => item(&menu_id(save)),
        None => FocusOverrideTarget::Block,
    };
    let menu_button = FocusItem::new(menu.clone())
        .label(title.clone())
        .navigation_overrides(overrides(side(previous), side(next), item(collapse), None))
        .on_click(open)
        .wrap(
            fx::track_hover(div().id(SharedString::from(menu.clone())), &menu)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .p(px(4.))
                .rounded(px(4.))
                .when(pointer, |d| d.cursor_pointer())
                .child(octicon("kebab-horizontal", 16., icon_color))
                .when(visible, |d| d.child(outline(1., 2., 4., theme::primary()))),
        );

    let context = s
        .open_menu
        .as_ref()
        .filter(|(open, _)| *open == key)
        .map(|(_, position)| {
            let exporting = s.exporting_key.as_deref() == Some(key.as_str());
            let backing = s.backing_up_key.as_deref() == Some(key.as_str());
            let export_label = if exporting {
                tr("settings.memcard_exporting")
            } else if ps1 {
                tr("settings.memcard_export_mcs")
            } else {
                tr("settings.memcard_export")
            };
            let backup_label = if backing {
                tr("settings.cloud_backing_up")
            } else {
                tr("settings.cloud_backup")
            };
            ContextMenu {
                key: format!("memcard-{}", token(&key)),
                items: vec![
                    ContextMenuItem::new("export", export_label)
                        .icon_asset("download-16", 16.)
                        .disabled(exporting)
                        .on_select({
                            let system = system.to_string();
                            let save = save.clone();
                            Handler::new(move |_, cx| export(system.clone(), save.clone(), cx))
                        }),
                    ContextMenuItem::new("backup", backup_label)
                        .icon_asset("upload", 16.)
                        .disabled(!subscribed || backing)
                        .on_select({
                            let system = system.to_string();
                            let save = save.clone();
                            Handler::new(move |_, cx| backup(system.clone(), save.clone(), cx))
                        }),
                ],
                position: *position,
                on_close: Handler::new(|_, cx| with(cx, |s| s.open_menu = None)),
                restore_focus_id: Some(menu.clone()),
            }
            .render(window)
        });

    let sku = save.sku.clone().unwrap_or_else(|| save.folder_name.clone());
    div()
        .w(px(width))
        .flex()
        .items_center()
        .gap(px(12.))
        .py(px(10.))
        .px(px(12.))
        .bg(rgb(0x0d0d0d))
        .border_1()
        .border_color(rgb(0x1c1c1c))
        .rounded(px(10.))
        .child(cover(save, window))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    line(14.)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(bright())
                        .child(title),
                )
                .child(
                    line(12.)
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_color(soft())
                        .children(region.and_then(|r| flag(r, window)))
                        .child(sku),
                )
                .child(line(12.).text_color(muted()).child(meta)),
        )
        .child(menu_button)
        .children(context)
        .into_any_element()
}

/// The scan modal and the remove-card confirmation, in the modal layer.
pub fn render_modals(state: &EmulationState, window: &mut Window) {
    let s = &state.memcards;
    if let Some(scan) = s.scan.as_ref()
        && let Some(modal) = render_scan_modal(scan, &s.scan_motion, window)
    {
        layer_portal(modal);
    }

    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let now = Instant::now();
    if !s.forget_motion.mounted(now) {
        return;
    }
    let name = s
        .forget_target
        .as_ref()
        .map(|(_, label)| label.clone())
        .unwrap_or_default();
    let modal = ConfirmationModal {
        layer_id: "emulation-memcard-forget-confirmation".into(),
        title: tr("settings.forget_memcard_card_title"),
        description: tr_with(
            "settings.forget_memcard_card_description",
            &[("name", name.into())],
        ),
        confirm_label: tr("settings.forget_memcard_card_confirm"),
        // the default Cancel label
        cancel_label: "Cancel".into(),
        on_close: Handler::new(|_, cx| set_forget_target(None, cx)),
        on_confirm: Handler::new(|_, cx| forget_card(cx)),
        loading: false,
        danger: true,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&s.forget_motion, window);
    if let Some(modal) = modal {
        layer_portal(modal);
    }
}

/// The scan modal.
fn render_scan_modal(scan: &Scan, motion: &ModalMotion, window: &mut Window) -> Option<AnyElement> {
    let viewport_w = f32::from(window.viewport_size().width);
    let complete = scan.phase == Phase::Done;
    let error = scan.phase == Phase::Error;
    let pending = !complete && !error;
    let percent = if scan.total > 0 {
        ((scan.processed as f32 / scan.total as f32) * 100.)
            .round()
            .min(100.)
    } else {
        0.
    };
    let fill = eased_width(
        &format!("memcard-scan-{}", scan.run),
        percent / 100.,
        180.,
        window,
    );
    let phase_label = match scan.phase {
        Phase::Error => tr("settings.memcard_scan_failed"),
        Phase::Done => tr("settings.memcard_scan_complete"),
        Phase::Scanning => tr("settings.memcard_scanning"),
        Phase::Matching => tr("settings.memcard_matching"),
    };
    let matched = if complete {
        scan.summary.map(|s| s.matched).unwrap_or(scan.matched)
    } else {
        scan.matched
    };
    let saves = scan.summary.map(|s| s.save_count).unwrap_or(scan.processed);
    let count = tr_with(
        "settings.setup_scan_count",
        &[
            ("processed", (scan.processed as i64).into()),
            ("total", (scan.total.max(scan.processed) as i64).into()),
        ],
    );
    let current = scan.current.clone();
    let message = scan.error.clone();

    Modal {
        layer_id: "emulation-memcard-scan-modal".into(),
        title: tr("settings.memory_cards_section_title"),
        description: Some(tr("settings.memcard_scan_intro")),
        initial_focus_id: Some(SCAN_MODAL_CANCEL_BUTTON_ID.into()),
        on_close: Handler::new(|_, cx| close_scan(cx)),
        close_on_backdrop: !pending,
        close_on_b: !pending,
        busy: pending,
        style: ModalStyle {
            // the scan modal: 640px, at most the window less 64px
            width: 640f32.min(viewport_w - 64.),
            ..ModalStyle::default()
        },
        cover_image: None,
    }
    .render(motion, window, move |window| {
        Group::vertical(SCAN_MODAL_REGION_ID).scope(|| {
            let meta = |text: SharedString| {
                div()
                    .text_size(px(crate::big_picture::components::copy_size::label(14.)))
                    .line_height(px(14. * 1.45))
                    .text_color(muted())
                    .child(text)
            };
            let stat = |label: SharedString, value: usize| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACING_UNIT))
                    .p(px(theme::spacing(2.5)))
                    .border_1()
                    .border_color(theme::white(0.06))
                    .rounded(px(8.))
                    .bg(rgb(0x0d0d0d))
                    .child(line(13.).text_color(muted()).child(label))
                    .child(
                        div()
                            .text_size(px(22.))
                            .line_height(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(bright())
                            .child(value.to_string()),
                    )
            };
            let narrow = viewport_w <= 820.;
            let copy = div()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(2.)))
                .child(
                    line(18.)
                        .font_weight(FontWeight::BOLD)
                        .text_color(bright())
                        .child(phase_label),
                )
                .map(|d| {
                    if error {
                        d.child(meta(
                            message
                                .clone()
                                .map(SharedString::from)
                                .unwrap_or_else(|| tr("settings.memcard_scan_failed")),
                        ))
                    } else {
                        d.child(
                            div()
                                .w_full()
                                .h(px(10.))
                                .overflow_hidden()
                                .rounded(px(999.))
                                .bg(theme::white(0.08))
                                .child(
                                    div().h_full().w(gpui::relative(fill)).rounded(px(999.)).bg(
                                        linear_gradient(
                                            90.,
                                            linear_color_stop(rgb(0xf6746b), 0.),
                                            linear_color_stop(rgb(0xff8d85), 1.),
                                        ),
                                    ),
                                ),
                        )
                        .child(meta(count.clone()))
                        .children(current.clone().map(|c| meta(c.into())))
                    }
                })
                .child(
                    div()
                        .flex()
                        .when(narrow, |d| d.flex_col())
                        .gap(px(theme::spacing(2.)))
                        .child(stat(tr("settings.memcard_stat_matched"), matched).flex_1())
                        .child(stat(tr("settings.memcard_stat_saves"), saves).flex_1()),
                );
            let actions = Group::horizontal(SCAN_MODAL_ACTIONS_REGION_ID).scope(|| {
                // built in here: right goes from one to the other
                let cancel = Button::new(
                    SCAN_MODAL_CANCEL_BUTTON_ID,
                    if pending {
                        tr("settings.setup_cancel_scan")
                    } else {
                        crate::big_picture::components::exact("Close")
                    },
                )
                .variant(Variant::Secondary)
                .on_click(Handler::new(|_, cx| close_scan(cx)))
                .render(window);
                let continue_button =
                    Button::new(SCAN_MODAL_CONTINUE_BUTTON_ID, tr("settings.setup_continue"))
                        .disabled(!complete)
                        .on_click(Handler::new(|_, cx| complete_scan(cx)))
                        .render(window);
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap(px(theme::spacing(2.)))
                    .child(cancel)
                    .child(continue_button)
                    .into_any_element()
            });
            // the modal's blocks 16px apart
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(nav::elements::region_probe(SCAN_MODAL_REGION_ID))
                .child(copy)
                .child(actions)
                .into_any_element()
        })
    })
}
