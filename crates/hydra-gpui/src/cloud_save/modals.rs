//! The custom path approval modal: the overwrite warning, the purpose's
//! description, the cloud files (a summary that opens the list), the
//! destination with Choose folder / file, the error or hint, and the
//! purpose's confirm button.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px, svg,
};
use hydra_i18n::Arg;

use super::panel::spinner;
use super::ui::{self, ApprovalState, CustomPathKind, Layer, bytes, t, t_count, with};
use crate::assets::icon;
use crate::components::modal::{ModalSpec, modal_frame_sized};
use crate::components::{ButtonTheme, button};
use crate::theme::{self, hex, white};

/// The file list's caret turns over 200ms.
const CARET: Duration = Duration::from_millis(200);

/// The file list is open (it starts closed for each approval).
#[derive(Default)]
struct Expand {
    id: Option<String>,
    open: bool,
    changed_at: Option<Instant>,
    /// The caret's turn when the last toggle came (it eases on from there).
    from: f32,
}

thread_local! {
    static EXPAND: RefCell<Expand> = RefCell::new(Expand::default());
}

/// Closes the approval: not while selecting or confirming.
pub(super) fn approval_close() {
    if super::destinations::is_open() {
        super::destinations::close();
        return;
    }
    let closed = with(|s| {
        if s.approval.selecting || s.approval.confirming {
            return None;
        }
        let id = s.approval.approval.as_ref().map(|a| a.id.clone());
        s.approval = ApprovalState::default();
        s.approval_shown_id = None;
        Some(id)
    })
    .flatten();
    let Some(id) = closed else { return };
    ui::close_layer(Layer::Approval);
    if let (Some(id), Some(a)) = (id, ui::actions()) {
        a.approval_dismiss(&id);
    }
}

fn choose(kind: CustomPathKind) {
    if super::destinations::is_open() {
        super::destinations::select();
        return;
    }
    let Some(id) = ui::approval_id_if_idle() else {
        return;
    };
    ui::update_approval(|a| {
        a.selecting = true;
        a.error_key = None;
    });
    if let Some(a) = ui::actions() {
        a.approval_choose_path(&id, kind);
    }
}

fn confirm() {
    if super::destinations::is_open() {
        super::destinations::confirm();
        return;
    }
    let Some(id) = ui::approval_id_if_idle() else {
        return;
    };
    ui::update_approval(|a| {
        a.confirming = true;
        a.error_key = None;
    });
    if let Some(a) = ui::actions() {
        a.approval_confirm(&id);
    }
}

/// The destination flow seen as a manual-sync approval of a folder.
fn destination_approval(
    flow: &super::destinations::Flow,
) -> hydra_cloud_save::model::CustomPathApproval {
    let destination = flow.pending.clone().unwrap_or_else(|| unreachable!());
    hydra_cloud_save::model::CustomPathApproval {
        id: format!(
            "emulator-destination:{}:{}",
            destination.raw_path, destination.kind
        ),
        game_id: hydra_cloud_save::model::GameId::new("", ""),
        purpose: "manual-sync".into(),
        raw_path: destination.raw_path.clone(),
        kind: Some("dir".into()),
        suggested_path: destination.path_hint.clone(),
        selected_path: flow.selected.clone(),
        can_use_suggested_path: false,
        file_count: destination.file_count,
        total_size_bytes: 0,
        files: Vec::new(),
        snapshot_id: None,
        snapshot_version: None,
    }
}

fn approval_description_key(purpose: &str) -> &'static str {
    match purpose {
        "manual-sync" => "cloud_save_v2_path_approval_manual_sync_description",
        "custom-path-rebind" => "cloud_save_v2_path_approval_rebind_description",
        _ => "cloud_save_v2_path_approval_description",
    }
}

fn approval_action_key(purpose: &str, confirming: bool) -> &'static str {
    match (purpose, confirming) {
        ("manual-sync", true) => "cloud_save_v2_path_approval_manual_sync_running",
        ("custom-path-rebind", true) => "cloud_save_v2_path_approval_rebind_running",
        (_, true) => "cloud_save_v2_path_approval_restoring",
        ("manual-sync", false) => "cloud_save_v2_path_approval_manual_sync_confirm",
        ("custom-path-rebind", false) => "cloud_save_v2_path_approval_rebind_confirm",
        (_, false) => "cloud_save_v2_path_approval_confirm",
    }
}

/// The caret's turn (0 closed .. 1 open) and whether it is still turning.
fn caret_turn(now: Instant) -> (f32, bool) {
    EXPAND.with(|e| {
        let e = e.borrow();
        let target = if e.open { 1.0 } else { 0.0 };
        let Some(at) = e.changed_at else {
            return (target, false);
        };
        let p = (now.saturating_duration_since(at).as_secs_f32() / CARET.as_secs_f32()).min(1.0);
        let turn = e.from + (target - e.from) * theme::ease(p);
        (turn, p < 1.0)
    })
}

/// The approval's file list: the files (32px rows, at most 220px, then it
/// scrolls with the animated wheel).
fn file_list(
    files: &[hydra_cloud_save::model::ApprovalFile],
    (scroll, wheel): (
        gpui::ScrollHandle,
        crate::components::smooth_wheel::SmoothWheel,
    ),
) -> AnyElement {
    let content = (files.len() as f32 * 33. - 1.).max(0.);
    let height = content.clamp(0., 220.) + 1.;
    // past 220px: the scrollbar, the rows 9px narrower
    let overflows = content > 220.;
    let thumb = THUMB.with(|t| t.clone());
    if let Some(to) = thumb.take_pending() {
        scroll.set_offset(gpui::point(px(0.), px(-to)));
    }
    let offset = -f32::from(scroll.offset().y);
    let max = (content - 220.).max(0.);
    let list = div()
        .id("cloud-approval-files")
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .children(files.iter().enumerate().map(|(i, f)| {
            // 32px rows; the rule above the second on is extra (33px pitch)
            div()
                .h(px(if i > 0 { 33. } else { 32. }))
                .pl(px(12.))
                .pr(px(if overflows { 21. } else { 12. }))
                .flex()
                .items_center()
                .gap(px(12.))
                .when(i > 0, |d| d.border_t_1().border_color(white(0.04)))
                .text_size(px(theme::SMALL_SIZE))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(hex(theme::BODY))
                        .child(f.name.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(hex(theme::SUBTLE))
                        .child(bytes(f.size_bytes)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(hex(theme::SUBTLE))
                        .child(ui::date_time(&f.last_modified_at)),
                )
        }));
    div()
        .relative()
        .h(px(height))
        .border_t_1()
        .border_color(white(0.06))
        .child(list)
        .child(wheel.layer(scroll))
        .when(overflows, |d| {
            d.child(div().absolute().top(px(1.)).right_0().child(
                crate::components::scroll_area::scrollbar(220., content, offset, max, thumb),
            ))
        })
        .into_any_element()
}

thread_local! {
    /// The approval list's scrollbar thumb.
    static THUMB: crate::components::scroll_area::Thumb = Default::default();
}

/// The modal (560px).
pub(super) fn render_approval(
    now: Instant,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let files_scroll = window
        .use_keyed_state("cloud-approval-files-scroll", cx, |_, _| {
            (gpui::ScrollHandle::new(), Default::default())
        })
        .read(cx)
        .clone();
    let (a, anim) = with(|s| {
        (
            s.approval.clone(),
            s.layers[2].as_ref().map(super::layers::clone_anim),
        )
    })?;
    let anim = anim?;
    // the emulator destination flow borrows this modal (no approval then)
    let destination = super::destinations::current().filter(|_| a.approval.is_none());
    let a = match &destination {
        Some(flow) => ApprovalState {
            selecting: flow.selecting,
            confirming: flow.confirming,
            ..a
        },
        None => a,
    };
    let synthetic;
    let approval = match (&a.approval, &destination) {
        (Some(approval), _) => approval,
        (None, Some(flow)) => {
            synthetic = destination_approval(flow);
            &synthetic
        }
        _ => return None,
    };
    let (destination_path, destination_hint, folder_enabled) = destination
        .as_ref()
        .map(super::destinations::modal_fields)
        .map(|(p, h, e)| (Some(p), h, e))
        .unwrap_or((None, None, true));
    // a new approval: the file list starts collapsed
    EXPAND.with(|e| {
        let mut e = e.borrow_mut();
        if e.id.as_deref() != Some(approval.id.as_str()) {
            *e = Expand {
                id: Some(approval.id.clone()),
                open: false,
                changed_at: None,
                from: 0.0,
            };
        }
    });
    let busy = a.selecting || a.confirming;
    let has_remote_files = approval.file_count > 0;
    let file_kind = approval.kind.as_deref() == Some("file");
    // the translation's <br /> breaks the line
    let description = t(approval_description_key(&approval.purpose))
        .replace("<br />", "\n")
        .replace("<br/>", "\n");
    let summary = t_count(
        "cloud_save_v2_path_approval_file_summary",
        approval.file_count,
        &[("size", Arg::from(bytes(approval.total_size_bytes)))],
    );
    let path = destination_path.unwrap_or_else(|| {
        approval
            .selected_path
            .clone()
            .or_else(|| approval.suggested_path.clone())
            .unwrap_or_default()
    });
    let hint = if destination.is_some() {
        destination_hint.map(t).unwrap_or_default()
    } else if approval.selected_path.is_some() {
        String::new()
    } else {
        t("cloud_save_v2_path_approval_destination_unavailable")
    };
    let error = a.error_key.as_deref().map(t).unwrap_or_default();
    let can_confirm = approval.selected_path.is_some();
    let (turn, turning) = caret_turn(now);
    if turning {
        window.request_animation_frame();
    }
    let expanded = EXPAND.with(|e| e.borrow().open);

    let mut body = div()
        .pt(px(24.))
        // 25px / 17px from the card's outer edge
        .pb(px(24.))
        .px(px(16.))
        .flex()
        .flex_col()
        .gap(px(24.));
    if has_remote_files {
        body = body.child(
            // 13px from the outer edge (12px inside the 1px border)
            div()
                .p(px(12.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::rgba8(255, 193, 7, 0.3))
                .bg(theme::rgba8(255, 193, 7, 0.1))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    svg()
                        .path(icon("ph-warning-circle-fill"))
                        .size(px(20.))
                        .flex_none()
                        .text_color(hex(theme::WARNING)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::WARNING))
                        .child(t("cloud_save_v2_path_approval_warning")),
                ),
        );
    }
    body = body.child(
        div()
            .text_size(px(theme::SMALL_SIZE))
            .line_height(px(18.))
            .text_color(hex(theme::MUTED))
            .child(description),
    );
    if has_remote_files && destination.is_none() {
        body = body.child(
            div()
                .rounded(px(8.))
                .border_1()
                .border_color(white(0.06))
                .bg(white(0.03))
                .overflow_hidden()
                .child(
                    div()
                        .id("cloud-approval-summary")
                        .p(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .hover(|s| s.bg(white(0.03)))
                        .on_click(|_, _, cx| {
                            // a click mid-turn reverses from the angle it is at
                            let now = Instant::now();
                            let (current, _) = caret_turn(now);
                            EXPAND.with(|e| {
                                let mut e = e.borrow_mut();
                                e.from = current;
                                e.open = !e.open;
                                e.changed_at = Some(now);
                            });
                            cx.refresh_windows();
                        })
                        .child(
                            svg()
                                .path(icon("cloud-arrow-down-duotone"))
                                .size(px(22.))
                                .flex_none()
                                .text_color(hex(theme::BODY)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::MUTED))
                                .child(summary),
                        )
                        .child(
                            svg()
                                .path(icon("ph-caret-down-bold"))
                                .size(px(16.))
                                .flex_none()
                                .text_color(hex(theme::BODY))
                                .with_transformation(gpui::Transformation::rotate(gpui::radians(
                                    turn * std::f32::consts::PI,
                                ))),
                        ),
                )
                .when(expanded, |d| {
                    d.child(file_list(&approval.files, files_scroll))
                }),
        );
    }
    // the destination
    // a read-only field: its border lightens under the pointer (0.2s) and a
    // long path is cut at the edge (no ellipsis)
    let mut choose_row = div().flex().items_center().gap(px(8.)).child(
        div()
            .id("cloud-destination")
            .flex_1()
            .min_w_0()
            .h(px(40.))
            .px(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .transitions(|t| {
                t.border_color(gpui::MotionDurationExt::with_easing(
                    gpui::millis(200),
                    theme::ease,
                ))
            })
            .hover(|s| s.border_color(white(0.5)))
            .bg(hex(theme::DARK_BACKGROUND))
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(theme::BUTTON_SIZE))
            .text_color(hex(0xdadbe1))
            .child(path),
    );
    if file_kind {
        choose_row = choose_row.child(
            button("cloud-approval-file", ButtonTheme::Outline)
                .glyph("ph-file", 18.)
                .label(t("cloud_save_v2_path_approval_choose_file"))
                .disabled(busy)
                .on_click(|_, _, _| choose(CustomPathKind::File)),
        );
    }
    let folder =
        button("cloud-approval-folder", ButtonTheme::Outline).disabled(busy || !folder_enabled);
    let folder = if a.selecting {
        // the outline button's foreground
        folder.child(spinner(18., hex(theme::MUTED), window))
    } else {
        folder.glyph("ph-folder-open", 18.)
    };
    choose_row = choose_row.child(
        folder
            .label(t(if file_kind {
                "cloud_save_v2_path_approval_choose_folder"
            } else {
                "cloud_save_v2_path_approval_choose"
            }))
            .on_click(|_, _, _| choose(CustomPathKind::Dir)),
    );
    let note = if !error.is_empty() {
        Some((error, hex(theme::ERROR)))
    } else if !hint.is_empty() {
        Some((hint, hex(theme::BODY)))
    } else {
        None
    };
    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(theme::BODY))
                    .child(t("cloud_save_v2_path_approval_destination")),
            )
            .child(choose_row)
            .children(note.map(|(text, color)| {
                div()
                    .text_size(px(11.67))
                    .line_height(px(15.))
                    .text_color(color)
                    .child(text)
            })),
    );
    let ok = button("cloud-approval-confirm", ButtonTheme::Primary).disabled(busy || !can_confirm);
    let ok = if a.confirming {
        // the disabled primary button's foreground
        ok.child(spinner(18., theme::rgba8(16, 16, 16, 0.3), window))
    } else {
        ok
    };
    body = body.child(
        div().flex().justify_end().child(
            ok.label(t(approval_action_key(&approval.purpose, a.confirming)))
                .on_click(|_, _, _| confirm()),
        ),
    );
    let viewport = window.viewport_size();
    let width = 560f32.min(f32::from(viewport.width) - 48.0);
    Some(modal_frame_sized(
        "cloud-approval-modal",
        ModalSpec {
            title: SharedString::from(t("cloud_save_v2_path_approval_title")),
            description: None,
            large: false,
            no_padding: true,
            count: None,
        },
        Some(width),
        &anim,
        now,
        div().w_full().child(body).into_any_element(),
        move |_, _| {
            if !busy {
                approval_close();
            }
        },
    ))
}
