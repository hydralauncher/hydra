//! The file browser's emulator save destinations: the pending list, the
//! bound list, and the destination flow through the path approval modal
//! (select, confirm, close, remove).

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder, px, svg,
};
use hydra_cloud_save::emulator_destination::{self as store, Destination};
use hydra_cloud_save::model::{CloudSaveState, FileDetails, SyncTrigger};
use std::cell::RefCell;

use super::page::{self, spawn, with};
use super::ui::{self as cloud_save_ui, Layer, t};
use crate::assets::icon;
use crate::components::toast;
use crate::components::{ButtonTheme, button};
use crate::theme::{self, hex};

#[derive(Clone, Debug, Default)]
pub(super) struct Flow {
    /// The destination being linked (the modal shows while it's set).
    pub(super) pending: Option<Destination>,
    /// The folder bound to it.
    pub(super) selected: Option<String>,
    /// A sync into the bound folder was attempted.
    attempted: bool,
    /// An operation is running.
    pub(super) busy: bool,
    pub(super) selecting: bool,
    pub(super) confirming: bool,
}

thread_local! {
    static FLOW: RefCell<Flow> = RefCell::new(Flow::default());
}

fn flow<R>(f: impl FnOnce(&mut Flow) -> R) -> R {
    FLOW.with(|s| f(&mut s.borrow_mut()))
}

/// The flow for the approval modal's destination mode.
pub(super) fn current() -> Option<Flow> {
    flow(|f| f.pending.is_some().then(|| f.clone()))
}

pub(super) fn is_open() -> bool {
    flow(|f| f.pending.is_some())
}

/// The game page changed: the flow ends with it.
pub(super) fn reset() {
    flow(|f| *f = Flow::default());
}

fn refresh_ui() {
    crate::ui_thread::invoke(|cx| cx.refresh_windows());
}

fn error_toast(description: Option<&str>) {
    cloud_save_ui::toast_later(
        toast::Kind::Error,
        t("cloud_save_v2_emulator_destination_error_title"),
        description.map(t),
    );
}

/// A pending destination's button: the modal opens on it.
fn open(destination: Destination) {
    flow(|f| {
        *f = Flow {
            pending: Some(destination),
            ..Flow::default()
        }
    });
    cloud_save_ui::open_layer(Layer::Approval);
}

/// The folder picker, then the binding (the folder must be the one the
/// emulator is configured with).
pub(super) fn select() {
    let Some(destination) = flow(|f| (!f.busy).then(|| f.pending.clone()).flatten()) else {
        return;
    };
    let (Some(game), Some(ctx)) = (with(|c| c.state.game.clone()), page::ctx()) else {
        return;
    };
    flow(|f| {
        f.busy = true;
        f.selecting = true;
    });
    refresh_ui();
    let worker_game = game.clone();
    let (raw_path, kind) = (destination.raw_path.clone(), destination.kind.clone());
    spawn(
        &game,
        move || {
            store::assert_can_select(&ctx, &worker_game, &kind)?;
            let mut dialog = crate::services::file_dialog::FileDialog::new();
            if let Some(hint) = &destination.path_hint {
                dialog = dialog.set_directory(hint);
            }
            let Some(picked) = dialog.pick_folder() else {
                return Ok(false);
            };
            store::select(&ctx, &worker_game, &raw_path, &kind, &picked).map(|_| true)
        },
        move |result: Result<bool, hydra_cloud_save::Error>| {
            let hint = flow(|f| {
                f.busy = false;
                f.selecting = false;
                f.pending.as_ref().and_then(|p| p.path_hint.clone())
            });
            match result {
                Ok(true) => flow(|f| f.selected = hint),
                Ok(false) => {}
                Err(error) => {
                    let config = error.contains("cloud_save_emulator_destination_config");
                    if config {
                        // the picked folder isn't the emulator's: the user picks again
                        log::warn!("[Cloud Save] Emulator destination failed: {error}");
                    } else {
                        log::error!("[Cloud Save] Emulator destination failed: {error}");
                    }
                    error_toast(Some(if config {
                        "cloud_save_v2_emulator_destination_config_error"
                    } else {
                        "cloud_save_v2_emulator_destination_error"
                    }));
                }
            }
            refresh_ui();
        },
    );
}

/// A sync restores into the bound folder.
pub(super) fn confirm() {
    let ready = flow(|f| {
        let ready = f.pending.is_some() && f.selected.is_some() && !f.busy;
        if ready {
            f.busy = true;
            f.confirming = true;
            f.attempted = true;
        }
        ready
    });
    if !ready {
        return;
    }
    refresh_ui();
    page::file_browser_operation(
        |ctx, game, progress| {
            hydra_cloud_save::sync::sync_game(
                &ctx,
                &game,
                SyncTrigger::Manual,
                Some(progress),
                None,
                None,
            )
        },
        |result| {
            flow(|f| {
                f.busy = false;
                f.confirming = false;
            });
            match result {
                Ok(r) if r.final_state == CloudSaveState::Synced => {
                    flow(|f| *f = Flow::default());
                    cloud_save_ui::close_layer(Layer::Approval);
                    cloud_save_ui::toast_later(
                        toast::Kind::Success,
                        t("cloud_save_v2_emulator_destination_linked"),
                        None,
                    );
                }
                // a partial (or any other unsynced) result isn't linked: the
                // destination stays pending
                Ok(r) if r.final_state != CloudSaveState::Conflict => {
                    cloud_save_ui::toast_later(
                        toast::Kind::Error,
                        t("cloud_save_v2_partial"),
                        Some(t("cloud_save_v2_partial_unresolved_description")),
                    );
                }
                _ => error_toast(None),
            }
            refresh_ui();
        },
    );
}

/// The modal closed: a folder bound without a sync is unbound again.
pub(super) fn close() {
    let Some(previous) = flow(|f| {
        if f.busy || f.pending.is_none() {
            return None;
        }
        Some(std::mem::take(f))
    }) else {
        return;
    };
    cloud_save_ui::close_layer(Layer::Approval);
    let Some(destination) = previous.pending else {
        return;
    };
    if previous.selected.is_none() || previous.attempted {
        return;
    }
    remove_binding(destination.raw_path, destination.kind, false);
}

fn remove_binding(raw_path: String, kind: String, announce: bool) {
    let (Some(game), Some(ctx)) = (with(|c| c.state.game.clone()), page::ctx()) else {
        return;
    };
    flow(|f| f.busy = true);
    refresh_ui();
    let worker_game = game.clone();
    spawn(
        &game,
        move || store::remove_for_game(&ctx, &worker_game, &raw_path, &kind),
        move |result| {
            flow(|f| f.busy = false);
            match result {
                Ok(()) if announce => cloud_save_ui::toast_later(
                    toast::Kind::Success,
                    t("cloud_save_v2_emulator_destination_removed"),
                    None,
                ),
                Ok(()) => {}
                Err(error) => {
                    log::error!("[Cloud Save] Emulator destination removal failed: {error}");
                    error_toast(None);
                }
            }
            page::refresh_file_details();
            refresh_ui();
        },
    );
}

// ---- Big Picture's panel

/// A binding is running.
pub(crate) fn bp_binding() -> bool {
    flow(|f| f.busy)
}

/// The emulator destinations for Big Picture's panel, for the panel on screen
/// only: the first call for an emulator's game loads them. A failed load waits
/// for the next refresh, so drawing the panel never repeats it.
pub(crate) fn bp_destinations() -> Vec<Destination> {
    let first = with(|c| {
        let first = c.state.provider.is_some() && c.state.can_check() && !c.destinations_shown;
        c.destinations_shown |= first;
        first
    });
    if first {
        page::refresh_file_details();
    }
    super::ui::with(|s| {
        s.browser
            .details
            .as_ref()
            .and_then(|d| d.emulator_destinations.clone())
    })
    .flatten()
    .unwrap_or_default()
}

/// Big Picture's panel opened: a list it loaded before is loaded again.
pub(crate) fn bp_panel_opened() {
    if with(|c| c.destinations_shown) {
        page::refresh_file_details();
    }
}

/// Big Picture's Remove: unbind, then the details and the overview again,
/// and the "removed" toast.
pub(crate) fn bp_remove(raw_path: String, kind: String) {
    if flow(|f| f.busy) {
        return;
    }
    remove_binding(raw_path, kind, true);
    page::refresh();
}

/// Big Picture's destination button: the file explorer, the binding, then a
/// sync and the "linked" toast (no approval modal there). `region` holds the
/// button: the explorer only opens while that is there.
pub(crate) fn bp_select(destination: Destination, region: &'static str) {
    if flow(|f| f.busy) {
        return;
    }
    let (Some(game), Some(ctx)) = (with(|c| c.state.game.clone()), page::ctx()) else {
        return;
    };
    let opener = crate::big_picture::modals::file_explorer::Opener::new(region);
    // not busy yet: that disables the button, and the focus would leave it
    let (worker_game, kind) = (game.clone(), destination.kind.clone());
    spawn(
        &game,
        move || store::assert_can_select(&ctx, &worker_game, &kind),
        move |result| match result {
            Ok(()) if opener.is_there() => {
                crate::ui_thread::invoke(move |cx| bp_browse(destination, cx))
            }
            Ok(()) => {}
            Err(error) => error_toast(Some(bp_problem(&error.to_string()))),
        },
    );
}

fn bp_browse(destination: Destination, cx: &mut gpui::App) {
    use crate::big_picture::modals::file_explorer::{self, FileExplorerOptions};
    file_explorer::pick(
        FileExplorerOptions {
            title: t(if destination.kind == "state" {
                "cloud_save_v2_emulator_destination_states"
            } else {
                "cloud_save_v2_emulator_destination_saves"
            })
            .into(),
            initial_path: destination.path_hint.clone(),
            start_on_places: true,
            select_directory: true,
            on_select: std::rc::Rc::new(move |path, _| bp_bind(destination.clone(), path)),
            ..Default::default()
        },
        cx,
    );
}

/// Binds the picked folder, or the explorer says why it can't.
fn bp_bind(destination: Destination, path: String) {
    use crate::big_picture::modals::file_explorer;
    let (Some(game), Some(ctx)) = (with(|c| c.state.game.clone()), page::ctx()) else {
        return;
    };
    flow(|f| f.busy = true);
    let (worker_game, folder) = (game.clone(), path.clone());
    spawn(
        &game,
        move || {
            store::select(
                &ctx,
                &worker_game,
                &destination.raw_path,
                &destination.kind,
                std::path::Path::new(&folder),
            )
            .map(|_| ())
        },
        move |result: Result<(), hydra_cloud_save::Error>| {
            flow(|f| f.busy = false);
            match result {
                Ok(()) => {
                    crate::ui_thread::invoke(move |cx| file_explorer::close(&path, cx));
                    page::refresh_file_details();
                    bp_sync();
                }
                Err(error) => {
                    let why = t(bp_problem(&error.to_string())).into();
                    crate::ui_thread::invoke(move |cx| file_explorer::refuse(&path, why, cx));
                }
            }
            refresh_ui();
        },
    );
}

/// The text for a failed binding.
fn bp_problem(error: &str) -> &'static str {
    if error.contains("cloud_save_emulator_destination_config") {
        // the picked folder isn't the emulator's: the user picks again
        log::warn!("[Cloud Save] Emulator destination failed: {error}");
        "cloud_save_v2_emulator_destination_config_error"
    } else {
        log::error!("[Cloud Save] Emulator destination failed: {error}");
        "cloud_save_v2_emulator_destination_error"
    }
}

/// The sync into the folder just bound.
fn bp_sync() {
    flow(|f| {
        f.busy = true;
        f.attempted = true;
    });
    page::file_browser_operation(
        |ctx, game, progress| {
            hydra_cloud_save::sync::sync_game(
                &ctx,
                &game,
                SyncTrigger::Manual,
                Some(progress),
                None,
                None,
            )
        },
        |result| {
            flow(|f| f.busy = false);
            if matches!(&result, Ok(r) if r.final_state == CloudSaveState::Synced) {
                page::refresh_file_details();
                cloud_save_ui::toast_later(
                    toast::Kind::Success,
                    t("cloud_save_v2_emulator_destination_linked"),
                    None,
                );
            }
            refresh_ui();
        },
    );
}

/// The pending destinations (the inline warning with one button per group)
/// and the bound ones (their folder and Remove), above the toolbar.
pub(super) fn sections(details: &FileDetails, disabled: bool) -> Vec<AnyElement> {
    let destinations = details.emulator_destinations.clone().unwrap_or_default();
    let disabled = disabled || flow(|f| f.busy);
    let pending: Vec<Destination> = destinations
        .iter()
        .filter(|d| d.status != "bound")
        .cloned()
        .collect();
    let bound: Vec<Destination> = destinations
        .iter()
        .filter(|d| d.status == "bound")
        .cloned()
        .collect();
    let mut out = Vec::new();
    if !pending.is_empty() {
        // the inline warning: its buttons take the text color and an underline
        let mut buttons = div().flex().flex_wrap().gap(px(8.));
        for (index, destination) in pending.into_iter().enumerate() {
            let label = t(if destination.kind == "state" {
                "cloud_save_v2_emulator_destination_states"
            } else {
                "cloud_save_v2_emulator_destination_saves"
            });
            buttons = buttons.child(
                div()
                    .id(("cloud-destination-pending", index))
                    .h(px(32.))
                    .px(px(12.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::border())
                    .flex()
                    .items_center()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::ERROR))
                    .underline()
                    .when(!disabled, |d| {
                        d.cursor_pointer()
                            .on_click(move |_, _, _| open(destination.clone()))
                    })
                    .when(disabled, |d| d.opacity(0.5))
                    .child(label),
            );
        }
        out.push(
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .p(px(8.))
                .rounded(px(6.))
                .bg(theme::with_alpha(hex(theme::ERROR), 0.08))
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::ERROR))
                .child(
                    svg()
                        .path(icon("ph-warning-circle"))
                        .size(px(16.))
                        .flex_none()
                        .text_color(hex(theme::ERROR)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::BOLD)
                                .child(t("cloud_save_v2_unresolved_custom_path_name")),
                        )
                        .child(div().child(t("cloud_save_v2_partial_unresolved_description")))
                        .child(buttons),
                )
                .into_any_element(),
        );
    }
    if !bound.is_empty() {
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .min_w_0()
            .text_size(px(theme::SMALL_SIZE))
            .child(
                div()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(hex(theme::BODY))
                    .child(t("cloud_save_v2_emulator_destinations_title")),
            );
        for (index, destination) in bound.into_iter().enumerate() {
            let path = destination.selected_path.clone().unwrap_or_default();
            let (raw_path, kind) = (destination.raw_path.clone(), destination.kind.clone());
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .min_w_0()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(hex(theme::BODY))
                            .child(path),
                    )
                    .child(
                        button(("cloud-destination-remove", index), ButtonTheme::Outline)
                            .label(t("remove"))
                            .disabled(disabled)
                            .on_click(move |_, _, _| {
                                remove_binding(raw_path.clone(), kind.clone(), true)
                            })
                            .flex_none(),
                    ),
            );
        }
        out.push(list.into_any_element());
    }
    out
}

/// What the approval modal shows in destination mode: (path, hint key,
/// the folder button enabled).
pub(super) fn modal_fields(f: &Flow) -> (String, Option<&'static str>, bool) {
    let Some(destination) = f.pending.as_ref() else {
        return (String::new(), None, false);
    };
    let path = f
        .selected
        .clone()
        .or_else(|| destination.path_hint.clone())
        .unwrap_or_default();
    let hint = f
        .selected
        .is_none()
        .then_some(if destination.status == "unavailable" {
            "cloud_save_v2_emulator_destination_unavailable"
        } else {
            "cloud_save_v2_emulator_destination_config_error"
        });
    (path, hint, destination.path_hint.is_some())
}

/// `HYDRA_CLOUD_SAVE_MOCK_OPEN=destination`: the modal on the mock's
/// pending save folder.
pub(super) fn open_mock() {
    if let Some(first) = super::ui::mock::mock_destinations().into_iter().next() {
        open(first);
    }
}
