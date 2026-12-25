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

use gpui::{App, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};
use hydra_cloud_save::model::CustomPathApproval;

use crate::app::{tr, tr_count};
use crate::big_picture::components::exact;
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::tv_dialog::{
    Rows, Tone, TvButton, TvDialog, notice, paragraph, summary,
};
use crate::big_picture::modals::blocked_launch;
use crate::big_picture::nav::Handler;
use crate::big_picture::theme;

const APPROVAL_LAYER_ID: &str = "big-picture-cloud-save-path-modal-layer";
const SELECT_BUTTON_ID: &str = "big-picture-cloud-save-path-select";
const CONFIRM_BUTTON_ID: &str = "big-picture-cloud-save-path-confirm";
const BATTERY_LAYER_ID: &str = "big-picture-retroarch-battery-modal-layer";
const BATTERY_CLOSE_ID: &str = "big-picture-retroarch-battery-close";
const KEEP_LAYER_ID: &str = "big-picture-retroarch-battery-keep-layer";
const KEEP_CANCEL_ID: &str = "big-picture-retroarch-battery-keep-cancel";
const KEEP_CONFIRM_ID: &str = "big-picture-retroarch-battery-keep-confirm";

#[derive(Default)]
struct State {
    approval_motion: ModalMotion,
    /// The approval last shown (the exit draws it).
    approval: Option<(CustomPathApproval, Option<&'static str>, bool, bool)>,
    battery_motion: ModalMotion,
    battery: Option<(bool, Vec<String>, bool)>,
    /// The save the second question asks about.
    keep: Option<usize>,
    keep_motion: ModalMotion,
    /// The game whose launch asked for the battery save, and whether one
    /// was picked: its sync then shows, and Play after it.
    launch: Option<(String, String)>,
    picked: bool,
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
            root.pages.game.picker_explorer.open_large(options, cx)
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
    let can_confirm = !busy && approval.selected_path.is_some();
    let mut buttons = Rows::new([vec![SELECT_BUTTON_ID], vec![CONFIRM_BUTTON_ID]]);
    if !can_confirm && !confirming {
        buttons = Rows::new([vec![SELECT_BUTTON_ID]]);
    }
    let motion = STATE.with(|s| std::mem::take(&mut s.borrow_mut().approval_motion));
    TvDialog {
        layer_id: APPROVAL_LAYER_ID,
        title: t("cloud_save_v2_path_approval_title"),
        initial_focus: SELECT_BUTTON_ID.into(),
        back_label: "Close",
        on_close: Handler::new(|_, cx| {
            crate::cloud_save::page::approval_close();
            redraw(cx);
        }),
        busy,
        narrow: false,
        rows: buttons,
        footer: vec![
            TvButton::new(CONFIRM_BUTTON_ID, t(confirm_key))
                .disabled(!can_confirm && !confirming)
                .loading(confirming)
                .on_click(Handler::new(|_, cx| {
                    crate::cloud_save::page::approval_confirm();
                    redraw(cx);
                })),
        ],
    }
    .render(&motion, window, |sizes, buttons, window| {
        let mut content = Vec::new();
        if let Some(key) = error {
            content.push(notice(Tone::Error, t(key), sizes));
        } else if has_remote {
            content.push(notice(
                Tone::Warning,
                t("cloud_save_v2_path_approval_warning"),
                sizes,
            ));
        }
        content.push(paragraph(trans_lines(&t(description_key)), sizes));
        if has_remote {
            content.push(summary(
                "cloud-arrow-down",
                tr_count(
                    "game_details.cloud_save_v2_path_approval_file_summary",
                    approval.file_count as f64,
                    &[("size", bytes(approval.total_size_bytes).into())],
                ),
                sizes,
            ));
        }
        let target = approval.clone();
        let choose = TvButton::new(SELECT_BUTTON_ID, t("cloud_save_v2_path_approval_choose"))
            .icon("folder-open")
            .disabled(confirming)
            .loading(selecting)
            .on_click(Handler::new(move |_, cx| open_explorer(&target, cx)))
            .render(sizes, buttons, window);
        let unavailable = t("cloud_save_v2_path_approval_destination_unavailable");
        content.push(
            div()
                .flex()
                .flex_col()
                .gap(px(sizes.gap / 2.))
                .text_size(px(sizes.body))
                .line_height(px(sizes.body * 1.35))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(t("cloud_save_v2_path_approval_destination")),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(sizes.gap * 2. / 3.))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .px(px(sizes.gap * 2. / 3.))
                                .border_1()
                                .border_color(theme::white(0.2))
                                .rounded(px(12.))
                                .bg(theme::black(0.2))
                                .when(approval.selected_path.is_none(), |d| {
                                    d.text_color(theme::text_secondary())
                                })
                                .child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(displayed.clone()),
                                ),
                        )
                        .child(choose),
                )
                .when(approval.selected_path.is_none(), |d| {
                    d.child(
                        div()
                            .text_size(px(sizes.small))
                            .line_height(px(sizes.small * 1.35))
                            .text_color(theme::text_secondary())
                            .child(unavailable),
                    )
                })
                .into_any_element(),
        );
        content
    });
    STATE.with(|s| s.borrow_mut().approval_motion = motion);
}

/// The battery question of a launch it stopped.
pub(in crate::big_picture) fn open_battery_from_launch(
    shop: &str,
    object_id: &str,
    kind: &'static str,
) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.launch = Some((shop.to_string(), object_id.to_string()));
        s.picked = false;
    });
    crate::cloud_save::emulator::open_battery_conflict(Some(kind));
}

/// A ROM's path as its file's name over its folder; anything else whole.
fn battery_label(legacy: bool, label: &str) -> (SharedString, Option<SharedString>) {
    match label.rfind(['/', '\\']).filter(|_| !legacy) {
        Some(at) => (
            label[at + 1..].to_string().into(),
            Some(label[..at].to_string().into()),
        ),
        None => (label.to_string().into(), None),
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
        if live.is_none() {
            s.keep_motion.set_visible(false, now);
            // the pick went through: its sync shows, then Play
            if std::mem::take(&mut s.picked)
                && let Some((shop, object_id)) = s.launch.take()
            {
                blocked_launch::conflict::follow_sync(&shop, &object_id);
            }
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
    let ids: Vec<String> = (0..labels.len())
        .map(|index| format!("big-picture-retroarch-battery-{index}"))
        .collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    if !busy {
        rows.extend(ids.iter().map(|id| vec![id.clone()]));
    }
    rows.push(vec![BATTERY_CLOSE_ID.into()]);
    let close = Handler::new(|_, cx| {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.picked = false;
            s.launch = None;
        });
        crate::cloud_save::emulator::bp_battery_close();
        redraw(cx);
    });
    let failed = crate::cloud_save::page::state().sync_error;
    TvDialog {
        layer_id: BATTERY_LAYER_ID,
        title: t(title),
        initial_focus: BATTERY_CLOSE_ID.into(),
        back_label: "Close",
        on_close: close.clone(),
        busy: false,
        narrow: false,
        rows: Rows::new(rows),
        footer: vec![TvButton::new(BATTERY_CLOSE_ID, exact("Close")).on_click(close)],
    }
    .render(&motion, window, |sizes, rows, window| {
        let mut content = Vec::new();
        if failed {
            content.push(notice(Tone::Error, t("cloud_save_v2_sync_error"), sizes));
        }
        content.push(paragraph(t(description), sizes));
        let list: Vec<_> = labels
            .iter()
            .zip(&ids)
            .enumerate()
            .map(|(index, (label, id))| {
                let (name, folder) = battery_label(legacy, label);
                TvButton::new(id.clone(), name)
                    .icon("floppy-disk")
                    .row(folder)
                    .disabled(busy)
                    .on_click(Handler::new(move |_, cx| {
                        STATE.with(|s| {
                            let mut s = s.borrow_mut();
                            s.keep = Some(index);
                            s.keep_motion.set_visible(true, Instant::now());
                        });
                        redraw(cx);
                    }))
                    .render(sizes, rows, window)
            })
            .collect();
        content.push(
            div()
                .flex()
                .flex_col()
                .gap(px(sizes.gap * 2. / 3.))
                .children(list)
                .into_any_element(),
        );
        content
    });
    STATE.with(|s| s.borrow_mut().battery_motion = motion);
    render_keep(legacy, &labels, &picks, window);
}

/// "Keep this battery save?": the pick acts only after it.
fn render_keep(
    legacy: bool,
    labels: &[String],
    picks: &[std::rc::Rc<dyn Fn()>],
    window: &mut Window,
) {
    let (mounted, keep) = STATE.with(|s| {
        let s = s.borrow();
        (s.keep_motion.mounted(Instant::now()), s.keep)
    });
    let Some(index) = keep.filter(|_| mounted) else {
        return;
    };
    let name = labels
        .get(index)
        .map(|label| battery_label(legacy, label).0)
        .unwrap_or_default();
    let pick = picks.get(index).cloned();
    let back = Handler::new(|_, cx| {
        STATE.with(|s| {
            s.borrow_mut()
                .keep_motion
                .set_visible(false, Instant::now())
        });
        redraw(cx);
    });
    let motion = STATE.with(|s| std::mem::take(&mut s.borrow_mut().keep_motion));
    TvDialog {
        layer_id: KEEP_LAYER_ID,
        title: exact("Keep this battery save?"),
        initial_focus: KEEP_CANCEL_ID.into(),
        back_label: "Cancel",
        on_close: back.clone(),
        busy: false,
        narrow: true,
        rows: Rows::new([vec![KEEP_CANCEL_ID, KEEP_CONFIRM_ID]]),
        footer: vec![
            TvButton::new(KEEP_CANCEL_ID, exact("Cancel")).on_click(back),
            TvButton::new(KEEP_CONFIRM_ID, exact("Keep this save")).on_click(Handler::new(
                move |_, cx| {
                    STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        s.keep_motion.set_visible(false, Instant::now());
                        s.picked = true;
                    });
                    if let Some(pick) = &pick {
                        pick();
                    }
                    redraw(cx);
                },
            )),
        ],
    }
    .render(&motion, window, |sizes, _, _| {
        let mut content = vec![paragraph(name, sizes)];
        if !legacy {
            content.push(paragraph(exact("The others will be archived."), sizes));
        }
        content
    });
    STATE.with(|s| s.borrow_mut().keep_motion = motion);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rom_shows_its_name_over_its_folder() {
        let (name, folder) = battery_label(false, "D:\\ROMs\\GBA\\Metroid Fusion (USA).gba");
        assert_eq!(name.as_ref(), "Metroid Fusion (USA).gba");
        assert_eq!(folder.as_deref(), Some("D:\\ROMs\\GBA"));
        let (name, folder) = battery_label(true, "Cloud save 1 - 10/02/2026");
        assert_eq!(name.as_ref(), "Cloud save 1 - 10/02/2026");
        assert_eq!(folder, None);
    }
}
