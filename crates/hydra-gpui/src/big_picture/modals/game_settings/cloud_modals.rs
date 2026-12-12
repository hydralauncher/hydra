//! The custom path approval modal and the RetroArch battery modal: the
//! modals a sync opens when it needs them, over the cloud save modal.
//!
//! Data and actions are the main cloud save controller's
//! (`cloud_save::page::bp_approval`, `approval_select_path`,
//! `approval_confirm`, `approval_close`; `cloud_save::emulator::bp_battery`):
//! the destination is picked with Big Picture's file explorer, not a system
//! dialog. Every confirm restores or binds the user's saves: never pressed
//! in a test (`HYDRA_CLOUD_SAVE_MOCK_OPEN=battery-local|battery-legacy`
//! opens the picker with made-up candidates).

use std::cell::RefCell;
use std::time::Instant;

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};
use hydra_cloud_save::model::CustomPathApproval;

use crate::app::{tr, tr_count};
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle};
use crate::big_picture::components::{exact, icon};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;

const APPROVAL_LAYER_ID: &str = "big-picture-cloud-save-path-modal-layer";
const APPROVAL_REGION_ID: &str = "big-picture-cloud-save-path-approval";
const SELECT_BUTTON_ID: &str = "big-picture-cloud-save-path-select";
const BATTERY_LAYER_ID: &str = "big-picture-retroarch-battery-modal-layer";
const BATTERY_REGION_ID: &str = "big-picture-retroarch-battery-choices";

#[derive(Default)]
struct State {
    approval_motion: ModalMotion,
    /// The approval last shown (the exit draws it).
    approval: Option<(CustomPathApproval, Option<&'static str>, bool, bool)>,
    battery_motion: ModalMotion,
    battery: Option<(bool, Vec<String>, bool)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn t(key: &str) -> gpui::SharedString {
    exact(&tr(&format!("game_details.{key}")))
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// A size, as the main cloud save page writes it.
fn bytes(n: u64) -> String {
    crate::cloud_save::ui::bytes(n)
}

/// A description's `<br />` breaks as line breaks.
fn trans_lines(text: &str) -> String {
    text.replace("<br />", "\n")
        .replace("<br/>", "\n")
        .replace("<br>", "\n")
}

/// Big Picture's file explorer (the game page's picker) for a folder (or a
/// file too for a file path); the pick becomes the approval's path.
fn open_explorer(approval: &CustomPathApproval, cx: &mut App) {
    use crate::big_picture::modals::file_explorer::FileExplorerOptions;
    let initial = approval.selected_path.clone().or_else(|| {
        approval
            .can_use_suggested_path
            .then(|| approval.suggested_path.clone())
            .flatten()
    });
    let options = FileExplorerOptions {
        title: t("cloud_save_v2_path_approval_destination"),
        initial_path: initial,
        filters: Vec::new(),
        select_directory: true,
        select_file_and_directory: approval.kind.as_deref() == Some("file"),
        on_select: std::rc::Rc::new(|path: String, cx: &mut App| {
            if let Some(root) = crate::big_picture::root() {
                root.update(cx, |root, _| root.pages.game.picker_explorer.close());
            }
            crate::cloud_save::page::approval_select_path(path);
            redraw(cx);
        }),
    };
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            root.pages.game.picker_explorer.open(options, cx)
        });
    }
}

/// Both modals, into the modal layer (call where the cloud save modal is
/// drawn).
pub fn render(window: &mut Window) {
    render_approval(window);
    render_battery(window);
}

fn render_approval(window: &mut Window) {
    let now = Instant::now();
    let live = crate::cloud_save::page::bp_approval();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match &live {
            Some(_) if !s.approval_motion.visible() => s.approval_motion.set_visible(true, now),
            None if s.approval_motion.visible() => s.approval_motion.set_visible(false, now),
            _ => {}
        }
        if live.is_some() {
            s.approval = live.clone();
        }
    });
    let (mounted, shown) = STATE.with(|s| {
        let s = s.borrow();
        (s.approval_motion.mounted(now), s.approval.clone())
    });
    if !mounted {
        return;
    }
    let Some((approval, error, selecting, confirming)) = shown else {
        return;
    };
    let busy = selecting || confirming;
    let displayed = approval
        .selected_path
        .clone()
        .or_else(|| approval.suggested_path.clone())
        .unwrap_or_default();
    let manual = approval.purpose == "manual-sync";
    let rebind = approval.purpose == "custom-path-rebind";
    let has_remote = approval.file_count > 0;
    let description_key = if manual {
        "cloud_save_v2_path_approval_manual_sync_description"
    } else if rebind {
        "cloud_save_v2_path_approval_rebind_description"
    } else {
        "cloud_save_v2_path_approval_description"
    };
    let confirm_key = match (manual, rebind, confirming) {
        (true, _, true) => "cloud_save_v2_path_approval_manual_sync_running",
        (true, _, false) => "cloud_save_v2_path_approval_manual_sync_confirm",
        (_, true, true) => "cloud_save_v2_path_approval_rebind_running",
        (_, true, false) => "cloud_save_v2_path_approval_rebind_confirm",
        (_, _, true) => "cloud_save_v2_path_approval_restoring",
        _ => "cloud_save_v2_path_approval_confirm",
    };
    let viewport_w = f32::from(window.viewport_size().width);
    let motion = STATE.with(|s| std::mem::take(&mut s.borrow_mut().approval_motion));
    let element = Modal {
        layer_id: APPROVAL_LAYER_ID.into(),
        title: t("cloud_save_v2_path_approval_title"),
        description: None,
        initial_focus_id: Some(SELECT_BUTTON_ID.into()),
        on_close: Handler::new(|_, cx| {
            crate::cloud_save::page::approval_close();
            redraw(cx);
        }),
        close_on_backdrop: !busy,
        close_on_b: !busy,
        busy,
        // width: min(704px, the window's less 96px)
        style: ModalStyle {
            width: 704f32.min(viewport_w - 96.),
            ..ModalStyle::default()
        },
        cover_image: None,
    }
    .render(&motion, window, |window| {
        Group::vertical(APPROVAL_REGION_ID).scope(|| {
            let row = |glyph: &'static str, size: f32, color, text: String| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::spacing(3.)))
                    .p(px(theme::spacing(4.)))
                    .rounded(px(theme::spacing(2.)))
                    .child(icon(glyph, size, color))
                    .child(div().text_color(color).child(text))
            };
            let warning = has_remote.then(|| {
                row(
                    "warning-circle-fill",
                    22.,
                    crate::theme::hex(0xffd43b),
                    t("cloud_save_v2_path_approval_warning").to_string(),
                )
                .border_1()
                .border_color(theme::rgba8(255, 212, 59, 0.45))
                .bg(theme::rgba8(255, 184, 0, 0.12))
            });
            let summary = has_remote.then(|| {
                row(
                    "cloud-arrow-down-duotone",
                    24.,
                    theme::text(),
                    tr_count(
                        "game_details.cloud_save_v2_path_approval_file_summary",
                        approval.file_count as f64,
                        &[("size", bytes(approval.total_size_bytes).into())],
                    )
                    .to_string(),
                )
                .border_1()
                .border_color(theme::white(0.12))
                .bg(theme::secondary())
            });
            let target = approval.clone();
            let choose = Button::new(SELECT_BUTTON_ID, t("cloud_save_v2_path_approval_choose"))
                .variant(Variant::Secondary)
                .icon("folder-open", 22.)
                .disabled(busy)
                .loading(selecting)
                .on_click(Handler::new(move |_, cx| open_explorer(&target, cx)))
                .render(window);
            let small = |text: gpui::SharedString, color| {
                div()
                    .text_size(px(13.12))
                    .line_height(theme::normal_line_height(13.12))
                    .text_color(color)
                    .child(text)
            };
            let destination = div()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(2.)))
                .child(
                    div()
                        .text_size(px(13.6))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(t("cloud_save_v2_path_approval_destination")),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(theme::spacing(3.)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .p(px(theme::spacing(3.5)))
                                .border_1()
                                .border_color(theme::white(0.2))
                                .rounded(px(theme::spacing(2.)))
                                .bg(theme::black(0.2))
                                .text_color(theme::text())
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(if displayed.is_empty() {
                                    t("cloud_save_v2_path_approval_destination_unavailable")
                                        .to_string()
                                } else {
                                    displayed.clone()
                                }),
                        )
                        .child(div().flex_none().child(choose)),
                )
                .when(approval.selected_path.is_none(), |d| {
                    d.child(small(
                        t("cloud_save_v2_path_approval_destination_unavailable"),
                        theme::text_secondary(),
                    ))
                })
                .children(error.map(|key| small(t(key), crate::theme::hex(0xff6b7a))));
            let confirm = Button::new("big-picture-cloud-save-path-confirm", t(confirm_key))
                .disabled(busy || approval.selected_path.is_none())
                .loading(confirming)
                .on_click(Handler::new(|_, cx| {
                    crate::cloud_save::page::approval_confirm();
                    redraw(cx);
                }))
                .render(window);
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(7.)))
                .child(nav::elements::region_probe(APPROVAL_REGION_ID))
                .children(warning)
                .child(
                    div()
                        .line_height(gpui::relative(1.55))
                        .child(trans_lines(&t(description_key))),
                )
                .children(summary)
                .child(destination)
                .child(div().flex().justify_end().child(confirm))
                .into_any_element()
        })
    });
    STATE.with(|s| s.borrow_mut().approval_motion = motion);
    if let Some(element) = element {
        crate::big_picture::components::modal::layer_portal(element);
    }
}

fn render_battery(window: &mut Window) {
    let now = Instant::now();
    let live = crate::cloud_save::emulator::bp_battery();
    let picks: Vec<std::rc::Rc<dyn Fn()>> = live
        .as_ref()
        .map(|(_, list, _)| list.iter().map(|(_, pick)| pick.clone()).collect())
        .unwrap_or_default();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match &live {
            Some(_) if !s.battery_motion.visible() => s.battery_motion.set_visible(true, now),
            None if s.battery_motion.visible() => s.battery_motion.set_visible(false, now),
            _ => {}
        }
        if let Some((legacy, list, busy)) = &live {
            s.battery = Some((
                *legacy,
                list.iter().map(|(label, _)| label.clone()).collect(),
                *busy,
            ));
        }
    });
    let (mounted, shown) = STATE.with(|s| {
        let s = s.borrow();
        (s.battery_motion.mounted(now), s.battery.clone())
    });
    if !mounted {
        return;
    }
    let Some((legacy, labels, busy)) = shown else {
        return;
    };
    let motion = STATE.with(|s| std::mem::take(&mut s.borrow_mut().battery_motion));
    let (title, description) = if legacy {
        (
            "cloud_save_v2_legacy_battery_conflict_title",
            "cloud_save_v2_legacy_battery_conflict_description",
        )
    } else {
        (
            "cloud_save_v2_local_battery_conflict_title",
            "cloud_save_v2_local_battery_conflict_description",
        )
    };
    let element = Modal {
        layer_id: BATTERY_LAYER_ID.into(),
        title: t(title),
        description: Some(t(description)),
        initial_focus_id: Some("big-picture-retroarch-battery-0".into()),
        on_close: Handler::new(|_, cx| {
            crate::cloud_save::emulator::bp_battery_close();
            redraw(cx);
        }),
        close_on_backdrop: true,
        close_on_b: true,
        busy: false,
        style: ModalStyle::default(),
        cover_image: None,
    }
    .render(&motion, window, |window| {
        Group::vertical(BATTERY_REGION_ID).scope(|| {
            let buttons: Vec<AnyElement> = labels
                .iter()
                .enumerate()
                .map(|(index, label)| {
                    let pick = picks.get(index).cloned();
                    Button::new(
                        format!("big-picture-retroarch-battery-{index}"),
                        label.clone(),
                    )
                    .disabled(busy)
                    .full_width()
                    .on_click(Handler::new(move |_, cx| {
                        if let Some(pick) = &pick {
                            pick();
                        }
                        redraw(cx);
                    }))
                    .render(window)
                })
                .collect();
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(3.)))
                .child(nav::elements::region_probe(BATTERY_REGION_ID))
                .children(buttons)
                .into_any_element()
        })
    });
    STATE.with(|s| s.borrow_mut().battery_motion = motion);
    if let Some(element) = element {
        crate::big_picture::components::modal::layer_portal(element);
    }
}
