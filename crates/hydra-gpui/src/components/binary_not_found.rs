//! The Downloads page's modal when the game installer didn't run on Linux
//! (`open_game_installer` answered false: umu-run and Wine didn't start and
//! opening the file failed). A plain Modal: `binary_not_found_modal.title`,
//! its description, the instructions as the content; the X, Escape and a
//! press on the backdrop close it. It belongs to the Downloads page, so the
//! page draws its layer (`layer`).
//!
//! `HYDRA_DEV_BINARY_NOT_FOUND=1` opens it on the Downloads page.

use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Global, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Styled, Window, div,
};

use super::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::app::tr;

pub struct BinaryNotFound {
    anim: Option<ModalAnim>,
    focus: FocusHandle,
}

struct BinaryNotFoundGlobal(Entity<BinaryNotFound>);

impl Global for BinaryNotFoundGlobal {}

fn entity(cx: &mut App) -> Entity<BinaryNotFound> {
    if let Some(global) = cx.try_global::<BinaryNotFoundGlobal>() {
        return global.0.clone();
    }
    let entity = cx.new(|cx| BinaryNotFound {
        anim: None,
        focus: cx.focus_handle(),
    });
    cx.set_global(BinaryNotFoundGlobal(entity.clone()));
    entity
}

/// Opens the modal.
pub fn show(cx: &mut App) {
    entity(cx).update(cx, |m, cx| {
        m.anim = Some(ModalAnim::opening());
        cx.notify();
    });
}

/// The modal's window layer while it shows (the Downloads page's render).
pub fn layer(window: &Window, cx: &App) -> Option<AnyElement> {
    let entity = cx.try_global::<BinaryNotFoundGlobal>()?.0.clone();
    entity.read(cx).anim.as_ref()?;
    Some(crate::overlay::window_layer(
        window,
        crate::overlay::priority::MODAL,
        entity,
    ))
}

/// HYDRA_DEV_BINARY_NOT_FOUND: the modal, once (the Downloads page calls it
/// on its first render).
pub fn dev_show_once(cx: &mut App) {
    thread_local! {
        static SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if std::env::var_os("HYDRA_DEV_BINARY_NOT_FOUND").is_some() && !SHOWN.with(|s| s.replace(true))
    {
        cx.defer(show);
    }
}

impl BinaryNotFound {
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(anim) = self.anim.as_mut() {
            anim.close();
        }
        cx.notify();
    }
}

impl Render for BinaryNotFound {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.anim.as_ref().is_some_and(|a| a.done(now)) {
            self.anim = None;
        }
        let Some(anim) = self.anim.as_ref() else {
            return div().into_any_element();
        };
        if anim.running(now) {
            window.request_animation_frame();
        }
        if !self.focus.contains_focused(window, cx) && !anim.closing {
            window.focus(&self.focus, cx);
        }
        let weak = cx.entity().downgrade();
        let frame = modal_frame(
            "binary-not-found-modal",
            ModalSpec {
                title: tr("binary_not_found_modal.title"),
                description: Some(tr("binary_not_found_modal.description")),
                large: false,
                no_padding: false,
                count: None,
            },
            anim,
            now,
            // the instructions are the Modal's children: bare text in
            // .modal__content
            div()
                .child(tr("binary_not_found_modal.instructions"))
                .into_any_element(),
            move |_, cx| {
                let _ = weak.update(cx, |m, cx| m.close(cx));
            },
        );
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|m: &mut BinaryNotFound, ev: &KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        m.close(cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .child(frame)
            .into_any_element()
    }
}
