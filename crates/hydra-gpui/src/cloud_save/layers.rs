//! The cloud save modals over the window: the panel modal, the file
//! browser, the custom path approval and the confirmation, stacked in that
//! order.

use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Global, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Styled, Window, div, px,
};
use hydra_cloud_save::model::ConflictResolution;

use super::ui::{self, Confirm, Layer, t, with};
use crate::components::modal::{ModalSpec, modal_frame};
use crate::components::{ButtonTheme, button};
use crate::theme::{self, hex};

pub struct Layers {
    focus: FocusHandle,
}

struct LayersGlobal(Entity<Layers>);

impl Global for LayersGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| Layers {
        focus: cx.focus_handle(),
    });
    cx.set_global(LayersGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<Layers>> {
    cx.try_global::<LayersGlobal>().map(|g| g.0.clone())
}

/// The panel modal closed: the file browser goes with it.
fn panel_closed() {
    with(|s| s.panel.launch_conflict_warning = false);
    ui::close_panel_modal();
    ui::close_file_browser();
    if let Some(a) = ui::actions() {
        a.panel_closed();
    }
}

/// The confirmation's Cancel (not while deleting).
pub(super) fn confirm_cancelled() {
    let confirm = with(|s| if s.deleting { None } else { s.confirm.take() }).flatten();
    let Some(confirm) = confirm else { return };
    ui::close_layer(Layer::Confirm);
    if let (Confirm::Conflict(_), Some(a)) = (&confirm, ui::actions()) {
        a.cancel_conflict_resolution();
    }
}

/// Escape: the top layer closes (as its own close would).
fn escape() {
    let top = with(|s| {
        s.layers
            .iter()
            .rposition(|l| l.as_ref().is_some_and(|a| !a.closing))
    })
    .flatten();
    match top {
        Some(4) => super::emulator::picker_closed(),
        Some(3) => confirm_cancelled(),
        Some(2) => super::modals::approval_close(),
        Some(1) => super::files::files_close_requested(),
        Some(0) => panel_closed(),
        _ => {}
    }
}

/// The confirmation: the description, then Cancel and the action.
fn confirm_body(window: &mut Window) -> Option<(gpui::SharedString, AnyElement)> {
    let (confirm, removing, deleting) =
        with(|s| (s.confirm.clone(), s.removing.is_some(), s.deleting))?;
    let confirm = confirm?;
    let (title, body, label, danger, busy) = match confirm {
        Confirm::Conflict(ConflictResolution::KeepLocal) => (
            t("cloud_save_v2_confirm_local_title"),
            t("cloud_save_v2_confirm_local_description"),
            t("cloud_save_v2_keep_local"),
            false,
            false,
        ),
        Confirm::Conflict(ConflictResolution::KeepRemote) => (
            t("cloud_save_v2_confirm_remote_title"),
            t("cloud_save_v2_confirm_remote_description"),
            t("cloud_save_v2_keep_remote"),
            false,
            false,
        ),
        Confirm::RemoveCustomPath(_) => (
            t("cloud_save_v2_remove_custom_path_title"),
            t("cloud_save_v2_remove_custom_path_description"),
            t("cloud_save_v2_remove"),
            false,
            removing,
        ),
        Confirm::Delete => (
            t("cloud_save_v2_delete_title"),
            t("cloud_save_v2_delete_description"),
            t(if deleting {
                "cloud_save_v2_deleting"
            } else {
                "cloud_save_v2_delete_confirm"
            }),
            true,
            deleting,
        ),
    };
    let _ = window;
    Some((
        title.into(),
        div()
            .pt(px(24.))
            .pb(px(24.))
            .px(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .text_color(hex(theme::BODY))
                    .child(body),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("cloud-confirm-cancel", ButtonTheme::Outline)
                            .label(t("cloud_save_v2_cancel"))
                            .disabled(busy)
                            .on_click(|_, _, _| confirm_cancelled()),
                    )
                    .child(
                        button(
                            "cloud-confirm-ok",
                            if danger {
                                ButtonTheme::Danger
                            } else {
                                ButtonTheme::Primary
                            },
                        )
                        .label(label)
                        .disabled(busy)
                        .on_click(|_, _, _| ui::confirm_accepted()),
                    ),
            )
            .into_any_element(),
    ))
}

impl Render for Layers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        // the finished exits go
        let Some(open) = with(|s| {
            for slot in s.layers.iter_mut() {
                if slot.as_ref().is_some_and(|a| a.done(now)) {
                    *slot = None;
                }
            }
            if s.layers.iter().flatten().any(|a| a.running(now)) {
                window.request_animation_frame();
            }
            [
                s.layers[0].is_some(),
                s.layers[1].is_some(),
                s.layers[2].is_some(),
                s.layers[3].is_some(),
                s.layers[4].is_some(),
            ]
        }) else {
            return div().into_any_element();
        };
        if !open.iter().any(|o| *o) {
            return div().into_any_element();
        }
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let mut stack = div().absolute().inset_0();
        // the panel modal (fit-content, 400..600px)
        if open[0] {
            let body = div()
                .pt(px(16.))
                .pb(px(16.))
                .px(px(16.))
                // fit-content: the card takes the body's and the title's
                // widths within its 400..600px
                .child(super::panel::panel(false, window))
                .into_any_element();
            let anim = with(|s| s.layers[0].as_ref().map(clone_anim)).flatten();
            if let Some(anim) = anim {
                stack = stack.child(modal_frame(
                    "cloud-panel-modal",
                    ModalSpec {
                        title: t("cloud_save_v2_modal_title").into(),
                        description: Some(t("cloud_save_v2_modal_description").into()),
                        large: false,
                        no_padding: true,
                        count: None,
                    },
                    &anim,
                    now,
                    body,
                    |_, _| panel_closed(),
                ));
            }
        }
        if open[1]
            && let Some(el) = super::files::render(now, window, cx)
        {
            stack = stack.child(el);
        }
        if open[2]
            && let Some(el) = super::modals::render_approval(now, window, cx)
        {
            stack = stack.child(el);
        }
        if open[3]
            && let Some((title, body)) = confirm_body(window)
        {
            let anim = with(|s| s.layers[3].as_ref().map(clone_anim)).flatten();
            if let Some(anim) = anim {
                stack = stack.child(modal_frame(
                    "cloud-confirm-modal",
                    ModalSpec {
                        title,
                        description: None,
                        large: false,
                        no_padding: true,
                        count: None,
                    },
                    &anim,
                    now,
                    body,
                    |_, _| confirm_cancelled(),
                ));
            }
        }
        if open[4]
            && let Some(el) = super::emulator::render_picker(now, window)
        {
            stack = stack.child(el);
        }
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    escape();
                    cx.stop_propagation();
                }
            }))
            .child(stack)
            .into_any_element()
    }
}

/// A copy of a layer's animation for this frame's drawing.
pub(super) fn clone_anim(
    anim: &crate::components::modal::ModalAnim,
) -> crate::components::modal::ModalAnim {
    crate::components::modal::ModalAnim {
        card: anim.card.clone(),
        backdrop: anim.backdrop.clone(),
        closing: anim.closing,
        scroll: anim.scroll.clone(),
    }
}
