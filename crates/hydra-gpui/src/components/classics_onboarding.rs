//! The classics onboarding modal for the pages that show it on their own:
//! Settings > Emulation (when it opens) and the Library's classics category
//! (once per visit). The three steps with their art, "Don't show again"
//! (checked by default), the step dashes easing their color and Next /
//! Explore. The catalogue keeps its own copy next to the recompilations
//! onboarding (`pages/catalogue/onboarding.rs`).

use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, MotionDurationExt, ParentElement, SharedString,
    Styled, Window, div, prelude::*, px,
};

use crate::app::{self, tr};
use crate::components::checkbox::checkbox;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::{ButtonTheme, button};
use crate::theme::{self, hex, white};

/// The `localStorage` key, the Electron app's, so an imported install keeps
/// the choice.
const STORAGE_KEY: &str = "hydra-classics-onboarding-dismissed";
const STEP_COUNT: usize = 3;

/// Whether the user turned the onboarding off with "Don't show again".
pub fn dismissed() -> bool {
    app::storage_get(STORAGE_KEY).as_deref() == Some("true")
}

struct Open {
    anim: ModalAnim,
    step: usize,
    dont_show: bool,
}

/// The modal's state in a page, and whether the page has shown it.
#[derive(Default)]
pub struct Slot {
    open: Option<Open>,
    triggered: bool,
}

impl Slot {
    /// Shows the modal once while `due`, unless it was dismissed. Returns
    /// whether it opened.
    pub fn trigger(&mut self, due: bool) -> bool {
        if !due || self.triggered || dismissed() {
            return false;
        }
        self.triggered = true;
        self.open = Some(Open {
            anim: ModalAnim::opening(),
            step: 0,
            dont_show: true,
        });
        true
    }

    /// The page closed: it may show the modal again and the modal goes.
    pub fn reset(&mut self) {
        self.triggered = false;
        self.open = None;
    }

    /// "Don't show again" is remembered, the modal closes.
    fn close(&mut self) {
        let Some(o) = self.open.as_mut() else {
            return;
        };
        if o.anim.closing {
            return;
        }
        if o.dont_show {
            app::storage_set(STORAGE_KEY, "true");
        }
        o.anim.close();
    }

    /// The modal as a window layer while it's open or closing. `get` finds
    /// this slot in the view.
    pub fn render<V: 'static>(
        &mut self,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<V>,
        get: fn(&mut V) -> &mut Slot,
    ) -> Option<AnyElement> {
        let now = Instant::now();
        if self.open.as_ref().is_some_and(|o| o.anim.done(now)) {
            self.open = None;
        }
        let o = self.open.as_ref()?;
        window.request_animation_frame();
        let (image, heading, body) = match o.step {
            0 => (
                "images/emulation/onboarding-1.png",
                "step1_heading",
                "step1_body",
            ),
            1 => (
                "images/emulation/onboarding-2.png",
                "step2_heading",
                "step2_body",
            ),
            _ => (
                "images/emulation/onboarding-3.png",
                "step3_heading",
                "step3_body",
            ),
        };
        let last = o.step >= STEP_COUNT - 1;
        let footer = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                checkbox(
                    SharedString::from(format!("{id}-dont-show")),
                    o.dont_show,
                    tr("classics_onboarding.dont_show_again"),
                    false,
                )
                .on_click(cx.listener(move |view: &mut V, _, _, cx| {
                    if let Some(o) = get(view).open.as_mut() {
                        o.dont_show = !o.dont_show;
                    }
                    cx.notify();
                })),
            )
            .child(div().flex_1())
            .child(div().flex().gap(px(8.)).children((0..STEP_COUNT).map(|i| {
                // the step dashes ease their color (0.2s)
                div()
                    .id(SharedString::from(format!("{id}-dot-{i}")))
                    .transitions(|t| t.bg(gpui::millis(200).with_easing(theme::ease)))
                    .w(px(24.))
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(if i <= o.step {
                        hex(0xc0c1c7)
                    } else {
                        hex(0x424244)
                    })
            })))
            .child(div().flex_1())
            .child(
                button(
                    SharedString::from(format!("{id}-next")),
                    ButtonTheme::Primary,
                )
                .label(if last {
                    tr("classics_onboarding.explore")
                } else {
                    tr("classics_onboarding.next")
                })
                .on_click(cx.listener(move |view: &mut V, _, _, cx| {
                    let slot = get(view);
                    match slot.open.as_mut() {
                        Some(o) if o.step < STEP_COUNT - 1 => o.step += 1,
                        _ => slot.close(),
                    }
                    cx.notify();
                })),
            );
        let content = div()
            .w(px(598.))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(195.))
                    .bg(hex(0x070707))
                    .overflow_hidden()
                    .child(crate::components::cover::cover(image)),
            )
            .child(div().h(px(1.)).bg(white(0.06)))
            .child(
                div()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(32.))
                    .child(
                        div()
                            .min_h(px(132.))
                            .flex()
                            .flex_col()
                            .gap(px(16.))
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::BOLD)
                                    .letter_spacing(px(0.21))
                                    .text_color(hex(0xc0c1c7))
                                    .child(tr(&format!("classics_onboarding.{heading}"))),
                            )
                            .child(
                                div()
                                    .line_height(px(21.))
                                    .letter_spacing(px(0.14))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(tr(&format!("classics_onboarding.{body}"))),
                            ),
                    )
                    .child(footer),
            )
            .into_any_element();
        let frame = modal_frame(
            id,
            ModalSpec {
                title: tr("classics_onboarding.title"),
                description: None,
                large: false,
                no_padding: true,
                count: None,
            },
            &o.anim,
            now,
            content,
            {
                let weak = cx.entity().downgrade();
                move |_, cx| {
                    let _ = weak.update(cx, |view, cx| {
                        get(view).close();
                        cx.notify();
                    });
                }
            },
        );
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            frame,
        ))
    }
}
