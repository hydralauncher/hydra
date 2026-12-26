//! The options modal's Transfer Game sections (the drive selector, the
//! transfer progress and the cancel confirmation) and the transfer's
//! toasts. The move itself is services/game_transfer.rs.

use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, millis, prelude::*, px,
    svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_bp_data::toast::ToastType;
use hydra_downloads::transfer::{self, Drive, Failure};
use serde_json::{Map, Value};

use super::GamePage;
use crate::app::{tr, tr_with};
use crate::assets::icon;
use crate::big_picture::prompts;
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button};
use crate::services::game_transfer;
use crate::theme::{self, ease, hex, rgba8, white};

/// The section's own state and the modal's drives.
pub struct TransferForm {
    drives: Vec<Drive>,
    selected: Option<String>,
    path_field: Entity<EditableTextState>,
    path: String,
    error: Option<SharedString>,
    preparing: bool,
    _sub: gpui::Subscription,
}

impl TransferForm {
    /// The form, and the available drives while the modal is open.
    pub fn new(cx: &mut Context<GamePage>) -> Self {
        let path_field = text_state(cx);
        let sub = cx.subscribe(
            &path_field,
            |page: &mut GamePage, state, _: &TextChanged, cx| {
                let value = state.read(cx).as_str().to_string();
                if let Some(f) = page.options.as_mut().map(|o| &mut o.transfer)
                    && f.path != value
                {
                    f.path = value;
                    f.selected = None;
                    f.error = None;
                    cx.notify();
                }
            },
        );
        let weak = cx.entity().downgrade();
        crate::ui_thread::spawn("drives", transfer::available_drives, move |drives, cx| {
            let _ = weak.update(cx, |page, cx| {
                if let Some(o) = page.options.as_mut() {
                    o.transfer.drives = drives;
                    cx.notify();
                }
            });
        });
        TransferForm {
            drives: Vec::new(),
            selected: None,
            path_field,
            path: String::new(),
            error: None,
            preparing: false,
            _sub: sub,
        }
    }
}

fn form(page: &mut GamePage) -> Option<&mut TransferForm> {
    page.options.as_mut().map(|o| &mut o.transfer)
}

/// A failed transfer's toast: its title and description.
fn failure_toast(failure: &Failure) -> (SharedString, Option<SharedString>) {
    let t = |key: &str| tr(&format!("game_details.{key}"));
    match failure {
        Failure::Cancelled => (t("transfer_cancelled"), None),
        Failure::NotEnoughSpace { needed, available } => (
            t("transfer_not_enough_space"),
            Some(tr_with(
                "game_details.not_enough_space_detail",
                &[
                    ("needed", crate::data::format_bytes(*needed as f64).into()),
                    (
                        "available",
                        crate::data::format_bytes(*available as f64).into(),
                    ),
                ],
            )),
        ),
        Failure::SameFolder => (t("transfer_same_folder"), None),
        Failure::InsideSource => (t("transfer_destination_inside_source"), None),
        Failure::DestinationExists => (t("transfer_destination_exists"), None),
        Failure::DestinationUnavailable => (t("transfer_destination_unavailable"), None),
        Failure::RootNotFound => (t("transfer_root_not_found"), None),
        Failure::GameNotFound => (t("transfer_game_not_found"), None),
        Failure::DatabaseUpdate => (t("transfer_failed"), Some(t("transfer_db_update_failed"))),
        Failure::Other(_) => (t("transfer_failed"), None),
    }
}

impl GamePage {
    /// Starts the transfer (from the section, then the modal)
    fn start_transfer(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_mut() else {
            return;
        };
        let (shop, object_id) = (o.shop.clone(), o.object_id.clone());
        let f = &mut o.transfer;
        let separator = if cfg!(windows) { '\\' } else { '/' };
        let dest = if let Some(drive) = &f.selected {
            let drive = if drive.len() > 1 && drive.ends_with(separator) {
                &drive[..drive.len() - 1]
            } else {
                drive.as_str()
            };
            format!("{drive}{separator}Hydra Games")
        } else if !f.path.trim().is_empty() {
            f.path.trim().to_string()
        } else {
            f.error = Some(tr("game_details.select_destination"));
            cx.notify();
            return;
        };
        f.error = None;
        f.preparing = true;
        cx.notify();
        let record: Option<Map<String, Value>> = crate::app::db().get_in(
            hydra_db::keys::GAMES,
            &hydra_db::keys::game(&shop, &object_id),
        );
        let title = record
            .as_ref()
            .and_then(|g| g.get("title"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let weak = cx.entity().downgrade();
        let id = hydra_db::keys::game(&shop, &object_id);
        game_transfer::start(&shop, &object_id, dest, cx, move |result, cx| {
            let tell = |kind, title, text, cx: &mut gpui::App| {
                let message = prompts::Message {
                    subject: prompts::Subject::Transfer,
                    kind,
                    title,
                    text,
                    game: Some(id.clone()),
                };
                prompts::tell(message, cx);
            };
            let error = match &result {
                Ok(_) => {
                    tell(
                        ToastType::Success,
                        tr("game_details.transfer_complete"),
                        Some(tr_with(
                            "game_details.transfer_complete_description",
                            &[("game", title.into())],
                        )),
                        cx,
                    );
                    None
                }
                Err(failure) => {
                    // a failed move logs itself (services/game_transfer.rs)
                    if matches!(failure, Failure::DatabaseUpdate) {
                        log::error!(target: "renderer", "Failed to update the game after its transfer");
                    }
                    let (title, message) = failure_toast(failure);
                    tell(ToastType::Error, title.clone(), message.clone(), cx);
                    Some(message.unwrap_or(title))
                }
            };
            let _ = weak.update(cx, |page, cx| {
                let path_field = page.options.as_ref().map(|o| o.transfer.path_field.clone());
                if let Some(f) = form(page) {
                    f.preparing = false;
                    f.error = error.clone();
                    if error.is_none() {
                        f.selected = None;
                        f.path.clear();
                    }
                }
                if error.is_none()
                    && let Some(field) = path_field
                {
                    field.update(cx, |t, cx| t.emplace("", cx));
                }
                cx.notify();
            });
        });
    }

    /// The Locations panel's transfer sections: the drive selector (an
    /// executable, no transfer running) or the progress.
    pub(super) fn render_transfer(
        &self,
        game: &Map<String, Value>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let o = self.options.as_ref()?;
        let executable = game
            .get("executablePath")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let state = game_transfer::state(&o.shop, &o.object_id).filter(|s| s.transferring());
        let size = game
            .get("installedSizeInBytes")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let title = game
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let header = |description: Option<SharedString>| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .text_size(px(21.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::BODY))
                        .child(tr("game_details.transfer_game")),
                )
                .children(description.map(|d| div().text_color(hex(theme::BODY)).child(d)))
        };
        if let Some(state) = state {
            return Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(header(None))
                    .child(progress(state, size, cx))
                    .into_any_element(),
            );
        }
        if executable.is_empty() {
            return None;
        }
        let f = &o.transfer;
        let label = if size > 0.0 {
            format!("{title} ({})", transfer::format_size(size))
        } else {
            title.to_string()
        };
        let effective = f.selected.is_some() || !f.path.trim().is_empty();
        let drives = (!f.drives.is_empty()).then(|| {
            div()
                .id("transfer-drives")
                .flex()
                .flex_col()
                .gap(px(8.))
                .max_h(px(240.))
                .overflow_y_scroll()
                .pr(px(4.))
                .mb(px(4.))
                .child(
                    div()
                        .mb(px(8.))
                        .text_size(px(theme::TINY_SIZE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .opacity(0.5)
                        .child(tr("game_details.transfer_available_drives").to_uppercase()),
                )
                .children(f.drives.iter().enumerate().map(|(i, drive)| {
                    drive_card(
                        i,
                        drive,
                        size,
                        f.selected.as_deref() == Some(drive.root.as_str()) && f.path.is_empty(),
                        cx,
                    )
                }))
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(header(Some(tr_with(
                    "game_details.transfer_game_description",
                    &[("game", label.into())],
                ))))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children(drives)
                        // a custom folder
                        .child(
                            div()
                                .mt(px(4.))
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.))
                                        .items_center()
                                        .child(div().flex_1().child(text_field(
                                            "transfer-path",
                                            &f.path_field,
                                            tr("game_details.transfer_destination_placeholder"),
                                            FieldTheme::Dark,
                                        )))
                                        .child(
                                            button("transfer-browse", ButtonTheme::Outline)
                                                .glyph("folder-open-14", 14.)
                                                .label(tr("game_details.transfer_browse"))
                                                .on_click(cx.listener(
                                                    |page: &mut GamePage, _, _, cx| {
                                                        page.browse_transfer(cx)
                                                    },
                                                )),
                                        ),
                                )
                                .children(f.error.clone().map(|error| {
                                    div()
                                        .mt(px(4.))
                                        .text_size(px(theme::SMALL_SIZE))
                                        .text_color(hex(theme::ERROR))
                                        .child(error)
                                })),
                        )
                        .child(
                            div()
                                .mt(px(4.))
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .child(
                                    button("transfer-clear", ButtonTheme::Outline)
                                        .label(tr("game_details.clear"))
                                        .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                            // clear: no drive, no path, no error
                                            let field = page
                                                .options
                                                .as_ref()
                                                .map(|o| o.transfer.path_field.clone());
                                            if let Some(f) = form(page) {
                                                f.selected = None;
                                                f.path.clear();
                                                f.error = None;
                                            }
                                            if let Some(field) = field {
                                                field.update(cx, |t, cx| t.emplace("", cx));
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    button("transfer-start", ButtonTheme::Danger)
                                        .disabled(!effective || f.preparing)
                                        .label(if f.preparing {
                                            tr("game_details.transfer_preparing")
                                        } else {
                                            tr("game_details.start_transfer")
                                        })
                                        .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                            page.start_transfer(cx)
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Browse: a folder, which replaces the drive.
    fn browse_transfer(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "transfer-browse",
            || crate::services::file_dialog::FileDialog::new().pick_folder(),
            move |picked, cx| {
                let Some(picked) = picked else {
                    return;
                };
                let path = picked.to_string_lossy().into_owned();
                let _ = weak.update(cx, |page, cx| {
                    let field = page.options.as_ref().map(|o| o.transfer.path_field.clone());
                    if let Some(f) = form(page) {
                        f.path = path.clone();
                        f.selected = None;
                        f.error = None;
                    }
                    if let Some(field) = field {
                        field.update(cx, |t, cx| t.emplace(&path, cx));
                    }
                    cx.notify();
                });
            },
        );
    }
}

/// A drive's card.
fn drive_card(
    i: usize,
    drive: &Drive,
    size: f64,
    selected: bool,
    cx: &mut Context<GamePage>,
) -> AnyElement {
    let no_space = (drive.free as f64) < size;
    let total = drive.total.max(1) as f64;
    let used = ((drive.total - drive.free.min(drive.total)) as f64 / total * 100.0).round();
    let game_pct = if size > 0.0 {
        (size / total * 100.0).min(100.0 - used)
    } else {
        0.0
    };
    let root = drive.root.clone();
    div()
        .id(("drive-card", i))
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(16.))
        .py(px(12.))
        .rounded(px(8.))
        .border_1()
        .map(|d| {
            if selected {
                d.border_color(white(0.35)).bg(white(0.08))
            } else {
                d.border_color(theme::border())
                    .bg(hex(theme::DARK_BACKGROUND))
            }
        })
        .transitions(|t| {
            t.bg(millis(150).with_easing(ease))
                .border_color(millis(150).with_easing(ease))
        })
        .map(|d| {
            if no_space {
                d.opacity(0.6)
                    .cursor(gpui::CursorStyle::OperationNotAllowed)
            } else {
                d.cursor_pointer()
                    .when(!selected, |d| {
                        d.hover(|s| s.bg(white(0.08)).border_color(white(0.15)))
                    })
                    .on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                        let field = page.options.as_ref().map(|o| o.transfer.path_field.clone());
                        if let Some(f) = form(page) {
                            f.selected = Some(root.clone());
                            f.path.clear();
                            f.error = None;
                        }
                        if let Some(field) = field {
                            field.update(cx, |t, cx| t.emplace("", cx));
                        }
                        cx.notify();
                    }))
            }
        })
        .child(
            svg()
                .path(icon("hard-drive-18"))
                .size(px(18.))
                .flex_none()
                .text_color(theme::with_alpha(hex(theme::MUTED), 0.7)),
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
                        .flex()
                        .justify_between()
                        .items_end()
                        .gap(px(8.))
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(theme::BODY_SIZE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::with_alpha(hex(theme::MUTED), 0.9))
                                .child(if drive.label.is_empty() {
                                    drive.root.clone()
                                } else {
                                    drive.label.clone()
                                }),
                        )
                        .child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .text_size(px(theme::SMALL_SIZE))
                                .map(|d| {
                                    if no_space {
                                        d.text_color(hex(theme::ERROR))
                                    } else {
                                        d.text_color(theme::with_alpha(hex(theme::MUTED), 0.8))
                                    }
                                })
                                .child(format!(
                                    "{} {} / {}",
                                    transfer::format_size(drive.free as f64),
                                    tr("game_details.transfer_free"),
                                    transfer::format_size(drive.total as f64)
                                )),
                        ),
                )
                // the bar: used, then the game's share after it
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(3.))
                        .rounded_full()
                        .bg(white(0.08))
                        .overflow_hidden()
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .bottom_0()
                                .w(gpui::relative(used as f32 / 100.0))
                                .rounded_full()
                                .bg(rgba8(168, 162, 158, 0.6)),
                        )
                        .when(game_pct > 0.0, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(gpui::relative(used as f32 / 100.0))
                                    .w(gpui::relative(game_pct as f32 / 100.0))
                                    .rounded_r_full()
                                    .opacity(0.9)
                                    .bg(gpui::linear_gradient(
                                        90.,
                                        gpui::linear_color_stop(hex(0x22c55e), 0.),
                                        gpui::linear_color_stop(hex(0x4ade80), 1.),
                                    ))
                                    .shadow(vec![
                                        gpui::BoxShadow::new(
                                            px(0.),
                                            px(0.),
                                            rgba8(74, 222, 128, 0.4),
                                        )
                                        .blur_radius(px(6.)),
                                    ]),
                            )
                        }),
                ),
        )
        .when(no_space, |d| {
            d.child(
                div()
                    .flex_none()
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme::with_alpha(hex(theme::ERROR), 0.25))
                    .bg(theme::with_alpha(hex(theme::ERROR), 0.15))
                    .text_size(px(theme::TINY_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hex(theme::ERROR))
                    .child(tr("game_details.transfer_insufficient_space")),
            )
        })
        .into_any_element()
}

/// The transfer's progress.
fn progress(state: game_transfer::State, size: f64, cx: &mut Context<GamePage>) -> AnyElement {
    let pct = (state.progress * 100.0).round();
    let speed = if state.speed > 0.0 {
        let mut text = format!(
            "{:.1} {}",
            state.speed,
            tr("game_details.transfer_speed_unit")
        );
        if state.eta > 0 {
            text.push_str(&format!(
                " • {}",
                tr_with(
                    "game_details.transfer_eta_label",
                    &[("eta", transfer::format_eta(state.eta).into())],
                )
            ));
        }
        SharedString::from(text)
    } else {
        tr("game_details.transfer_calculating")
    };
    div()
        .mt(px(8.))
        .child(
            div()
                .mb(px(8.))
                .flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(theme::BODY_SIZE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("game_details.transfer_moving_files")),
                )
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::MUTED))
                        .child(format!("{pct}%")),
                ),
        )
        .child(
            div()
                .mb(px(8.))
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(white(0.1))
                .overflow_hidden()
                .child(
                    div()
                        .id("transfer-fill")
                        .h_full()
                        .rounded_full()
                        .bg(white(0.9))
                        .w(gpui::relative(pct as f32 / 100.0))
                        // the width eases over 0.3s
                        .transitions(|t| t.w(millis(300).with_easing(ease))),
                ),
        )
        .child(
            div()
                .mb(px(8.))
                .flex()
                .justify_between()
                .text_size(px(theme::SMALL_SIZE))
                .opacity(0.7)
                .child(format!(
                    "{} / {}",
                    transfer::format_size(size * state.progress),
                    transfer::format_size(size)
                ))
                .child(speed),
        )
        .child(
            div().flex().justify_end().gap(px(8.)).child(
                button("transfer-cancel", ButtonTheme::Danger)
                    .glyph("x-lucide-12", 12.)
                    .label(tr("game_details.transfer_cancel_button"))
                    .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                        let Some(o) = page.options.as_ref() else {
                            return;
                        };
                        let (shop, object_id) = (o.shop.clone(), o.object_id.clone());
                        // the shared confirmation: the same backdrop and card
                        // as every other modal
                        crate::components::modal::confirm(
                            crate::components::modal::Confirm::new(
                                tr("game_details.transfer_cancel_title"),
                                tr("game_details.transfer_cancel_description"),
                                tr("game_details.transfer_cancel_confirm"),
                                tr("game_details.transfer_continue"),
                                true,
                                // cancel the transfer
                                move |_, _| game_transfer::cancel(&shop, &object_id),
                            ),
                            cx,
                        );
                    })),
            ),
        )
        .into_any_element()
}
