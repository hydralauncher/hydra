//! The catalogue's onboarding modals: the classics onboarding (three steps
//! with their art, in Classics) and the recompilation onboarding (the
//! animated stage: the pointer flips the Recompilations switch and the grid
//! lights up its ports), and which of them is due.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Rgba, SharedString, Styled,
    Window, div, img, prelude::*, px, svg,
};

use super::{CataloguePage, Mode};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::{ButtonTheme, button};
use crate::theme::{self, hex, white};

/// The classics onboarding's `localStorage` key (the Electron app's)
const ONBOARDING_DISMISSED: &str = "hydra-classics-onboarding-dismissed";
/// The recompilation onboarding's `localStorage` key (the Electron app's)
const RECOMP_ONBOARDING_DISMISSED: &str = "hydra-recompilation-onboarding-dismissed";
const RECOMP_STAGE_FRAME_INTERVAL: Duration = Duration::from_micros(33_333);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Classics,
    Recompilations,
}

pub(super) struct Onboarding {
    kind: Kind,
    anim: ModalAnim,
    step: usize,
    dont_show: bool,
    started: Instant,
}

/// The onboardings closed during this visit of the catalogue.
#[derive(Default)]
pub(super) struct Closed {
    classics: bool,
    recompilations: bool,
}

fn dismissed(key: &str) -> bool {
    app::storage_get(key).as_deref() == Some("true")
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    theme::mix(a, b, t)
}

/// The stage's timeline helpers (6s loop, p in 0..100).
fn seg(x: f32, a: f32, b: f32) -> f32 {
    ((x - a) / (b - a)).clamp(0.0, 1.0)
}

fn smooth(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

fn pulse(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    if x < a {
        0.0
    } else if x < b {
        smooth(seg(x, a, b))
    } else if x < c {
        1.0
    } else if x < d {
        1.0 - smooth(seg(x, c, d))
    } else {
        0.0
    }
}

impl CataloguePage {
    /// The catalogue opened: its closed refs start over.
    pub(super) fn reset_onboarding(&mut self) {
        self.onboarding_closed = Closed::default();
    }

    /// The due onboarding: the classics one in Classics, else the
    /// recompilations one once the feature flags arrived.
    pub(super) fn due_onboarding(&mut self, cx: &mut Context<Self>) {
        if self.onboarding.is_some() || !self.on_screen {
            return;
        }
        let kind = if self.mode == Mode::Classics
            && !self.onboarding_closed.classics
            && !dismissed(ONBOARDING_DISMISSED)
        {
            Kind::Classics
        } else if crate::services::features::loaded()
            && crate::services::features::enabled("RECOMPILATIONS")
            && !self.onboarding_closed.recompilations
            && !dismissed(RECOMP_ONBOARDING_DISMISSED)
        {
            Kind::Recompilations
        } else {
            return;
        };
        self.onboarding = Some(Onboarding {
            kind,
            anim: ModalAnim::opening(),
            step: 0,
            dont_show: true,
            started: Instant::now(),
        });
        cx.notify();
    }

    /// Classics with the Recompilations switch on.
    fn show_recompilations(&mut self, cx: &mut Context<Self>) {
        if self.mode != Mode::Classics {
            self.set_mode(Mode::Classics, cx);
        }
        self.filters.recompilation = Some("has".into());
        self.page = 1;
        self.refresh(cx);
    }

    fn close_onboarding(&mut self, show: bool, cx: &mut Context<Self>) {
        let Some(o) = self.onboarding.as_mut() else {
            return;
        };
        if o.anim.closing {
            return;
        }
        o.anim.close();
        // the recompilations show on the click, while the modal closes
        if show {
            self.show_recompilations(cx);
        }
        let Some(o) = self.onboarding.as_mut() else {
            return;
        };
        match o.kind {
            Kind::Classics => {
                if o.dont_show {
                    app::storage_set(ONBOARDING_DISMISSED, "true");
                }
                self.onboarding_closed.classics = true;
            }
            Kind::Recompilations => {
                if o.dont_show {
                    app::storage_set(RECOMP_ONBOARDING_DISMISSED, "true");
                }
                self.onboarding_closed.recompilations = true;
                if show {
                    // the classics onboarding is skipped too
                    self.onboarding_closed.classics = true;
                }
            }
        }
        cx.notify();
    }

    /// The footer: "Don't show again", the step dashes and the action.
    fn onboarding_footer(&self, o: &Onboarding, cx: &mut Context<Self>) -> AnyElement {
        let (label, last) = match o.kind {
            Kind::Classics => (
                if o.step >= 2 {
                    tr("classics_onboarding.explore")
                } else {
                    tr("classics_onboarding.next")
                },
                o.step >= 2,
            ),
            Kind::Recompilations => (tr("recompilation_onboarding.show_recompilations"), true),
        };
        let kind = o.kind;
        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                checkbox(
                    "onboarding-dont-show",
                    o.dont_show,
                    if kind == Kind::Classics {
                        tr("classics_onboarding.dont_show_again")
                    } else {
                        tr("recompilation_onboarding.dont_show_again")
                    },
                    false,
                )
                .on_click(cx.listener(|page, _, _, cx| {
                    if let Some(o) = page.onboarding.as_mut() {
                        o.dont_show = !o.dont_show;
                    }
                    cx.notify();
                })),
            )
            .child(div().flex_1())
            .when(kind == Kind::Classics, |d| {
                d.child(div().flex().gap(px(8.)).children((0..3).map(|i| {
                    // the step dots ease their color (0.2s)
                    div()
                        .id(("onboarding-dot", i))
                        .transitions(|t| {
                            t.bg(gpui::MotionDurationExt::with_easing(
                                gpui::millis(200),
                                crate::theme::ease,
                            ))
                        })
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
            })
            .child(
                button("onboarding-next", ButtonTheme::Primary)
                    .label(label)
                    .on_click(cx.listener(move |page, _, _, cx| {
                        if kind == Kind::Classics && !last {
                            if let Some(o) = page.onboarding.as_mut() {
                                o.step += 1;
                            }
                            cx.notify();
                            return;
                        }
                        page.close_onboarding(kind == Kind::Recompilations, cx);
                    })),
            )
            .into_any_element()
    }

    /// The recompilation stage: the 544px loop (6s) inside the 195px band.
    fn recomp_stage(p: f32) -> AnyElement {
        let switch_on = pulse(p, 40.0, 44.0, 90.0, 96.0);
        let grid_on = pulse(p, 44.0, 52.0, 88.0, 96.0);
        let badge_on = pulse(p, 46.0, 54.0, 88.0, 96.0);
        let blue = hex(theme::BRAND_BLUE);
        let at = |x: f32, y: f32| div().absolute().left(px(x)).top(px(y));
        // the stage's ::before: a 5.1px grid of 1px white dots at 4%
        let mut stage = div().relative().w(px(544.)).h(px(195.)).child(
            svg()
                .absolute()
                .inset_0()
                .size_full()
                .path(icon("recomp-onboarding-dots"))
                .text_color(white(0.04)),
        );
        // the Recompilations chip over the grid
        let lift = if p < 46.0 {
            3.0
        } else if p < 54.0 {
            3.0 * (1.0 - smooth(seg(p, 46.0, 54.0)))
        } else {
            0.0
        };
        stage = stage.child(
            at(32., 14. + lift)
                .h(px(16.))
                .px(px(6.))
                .rounded(px(4.))
                .border_1()
                .border_color(theme::rgba8(62, 98, 192, 0.6))
                .bg(theme::rgba8(62, 98, 192, 0.14))
                .opacity(badge_on)
                .flex()
                .items_center()
                .gap(px(5.))
                .child(div().size(px(5.)).rounded_full().bg(blue))
                .child(
                    div()
                        .text_size(px(8.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .letter_spacing(px(0.48))
                        .text_color(hex(theme::BODY))
                        .child(tr("catalogue.recompilations_filter").to_uppercase()),
                ),
        );
        // the 3x4 grid of cards; the diagonal ones are ports
        for i in 0..12 {
            let (row, column) = (i / 3, i % 3);
            let port = column == row % 3;
            let border = if port {
                mix(white(0.06), theme::rgba8(62, 98, 192, 0.85), grid_on)
            } else {
                white(0.06)
            };
            stage = stage.child(
                at(32. + 76. * column as f32, 36. + 46. * row as f32)
                    .w(px(68.))
                    .h(px(40.))
                    .rounded(px(4.))
                    .bg(hex(0x1c1c1c))
                    .border_1()
                    .border_color(border)
                    .opacity(if port { 1.0 } else { 1.0 - 0.86 * grid_on })
                    .child(
                        div()
                            .absolute()
                            .left(px(27.))
                            .top(px(4.))
                            .w(px(14.))
                            .h(px(20.))
                            .rounded(px(2.))
                            .bg(hex(0x2a2a2c)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(6.))
                            .top(px(29.))
                            .w(px(36.))
                            .h(px(4.))
                            .rounded(px(2.))
                            .bg(hex(0x2a2a2c)),
                    )
                    .when(port, |d| {
                        let s = 10.0 * (0.6 + 0.4 * badge_on);
                        d.child(
                            div()
                                .absolute()
                                .left(px(68. - 4. - 5. - s / 2.))
                                .top(px(4. + 5. - s / 2.))
                                .size(px(s))
                                .rounded(px(2.))
                                .bg(blue)
                                .opacity(badge_on),
                        )
                    }),
            );
        }
        // the grid fades out at the bottom
        stage = stage.child(
            at(24., 140.)
                .w(px(236.))
                .h(px(55.))
                .bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(theme::rgba8(7, 7, 7, 0.0), 0.),
                    gpui::linear_color_stop(theme::rgba8(7, 7, 7, 0.85), 1.),
                )),
        );
        // the mode toggle (Modern / Classics)
        let half = |glyph: &'static str, size: f32, label: SharedString, active: bool| {
            div()
                .flex_1()
                .h_full()
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .when(active, |d| {
                    d.border_1().border_color(white(0.08)).bg(white(0.04))
                })
                .child(if glyph == "classics" {
                    // the classics icon keeps its gradient stroke
                    gpui::img(icon(glyph))
                        .size(px(size))
                        .flex_none()
                        .into_any_element()
                } else {
                    svg()
                        .path(icon(glyph))
                        .size(px(size))
                        .text_color(if active {
                            hex(theme::MUTED)
                        } else {
                            hex(theme::SUBTLE)
                        })
                        .into_any_element()
                })
                .child(
                    div()
                        .text_size(px(8.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if active {
                            hex(theme::MUTED)
                        } else {
                            hex(theme::SUBTLE)
                        })
                        .child(label),
                )
        };
        stage = stage.child(
            at(308., 22.)
                .w(px(200.))
                .h(px(24.))
                .rounded(px(6.))
                .bg(hex(theme::DARK_BACKGROUND))
                .border_1()
                .border_color(white(0.06))
                .p(px(2.))
                .flex()
                .gap(px(1.))
                .child(half(
                    "device-desktop",
                    8.,
                    tr("catalogue.mode_modern_games"),
                    false,
                ))
                .child(half("classics", 9., tr("catalogue.mode_classics"), true)),
        );
        // the Recompilations switch row
        stage = stage
            .child(
                at(308., 52.)
                    .w(px(200.))
                    .h(px(30.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(mix(
                        white(0.05),
                        theme::rgba8(245, 245, 245, 0.3),
                        switch_on,
                    ))
                    .bg(hex(theme::BACKGROUND)),
            )
            .child(at(318., 64.).size(px(6.)).rounded_full().bg(blue))
            .child(
                at(330., 59.)
                    .text_size(px(10.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hex(theme::MUTED))
                    .child(tr("catalogue.recompilations_filter")),
            )
            .child(
                at(474., 60.)
                    .w(px(26.))
                    .h(px(14.))
                    .rounded(px(7.))
                    .bg(mix(hex(0x2a2a2c), hex(0xf5f5f5), switch_on))
                    .child(
                        div()
                            .absolute()
                            .left(px(2. + 12. * switch_on))
                            .top(px(2.))
                            .size(px(10.))
                            .rounded_full()
                            .bg(mix(
                                hex(theme::SUBTLE),
                                hex(theme::DARK_BACKGROUND),
                                switch_on,
                            )),
                    ),
            );
        // the filter sections under it
        for (key, top, color, count, dimmed) in [
            ("catalogue.platforms", 90.0, 0x1c9749, "12", true),
            ("catalogue.genres", 126.0, 0x7c3aed, "28", true),
            ("catalogue.tags", 160.0, 0xe11d48, "447", false),
        ] {
            let o = if dimmed { 0.3 } else { 1.0 };
            stage = stage.child(
                at(308., top)
                    .w(px(200.))
                    .h(px(29.))
                    .rounded(px(4.))
                    .bg(hex(theme::BACKGROUND))
                    .border_1()
                    .border_color(white(0.05))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        svg()
                            .path(icon("chevron-down"))
                            .size(px(7.))
                            .text_color(hex(theme::BODY))
                            .opacity(o),
                    )
                    .child(div().size(px(5.)).rounded_full().bg(hex(color)).opacity(o))
                    .child(
                        div()
                            .text_size(px(9.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(hex(theme::MUTED))
                            .opacity(o)
                            .child(tr(key)),
                    )
                    .child(
                        div()
                            .px(px(4.))
                            .py(px(1.))
                            .rounded(px(3.))
                            .bg(white(0.1))
                            .opacity(o)
                            .text_size(px(7.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(white(0.7))
                            .child(count),
                    ),
            );
        }
        // the click ripple on the switch
        let t1 = 1.0 - (1.0 - seg(p, 37.0, 40.0)).powi(2);
        let t2 = 1.0 - (1.0 - seg(p, 40.0, 56.0)).powi(2);
        let ripple_scale = if p < 40.0 {
            0.4 + 0.2 * t1
        } else {
            0.6 + 1.1 * t2
        };
        let ripple_opacity = if p < 37.0 {
            0.0
        } else if p < 40.0 {
            0.8 * t1
        } else if p < 56.0 {
            0.8 * (1.0 - t2)
        } else {
            0.0
        };
        let r = 24.0 * ripple_scale;
        stage = stage.child(
            at(475. + 12. - r / 2., 55. + 12. - r / 2.)
                .size(px(r))
                .rounded_full()
                .border_1()
                .border_color(hex(theme::MUTED))
                .opacity(ripple_opacity),
        );
        // the pointer: to the switch, the press, then over the grid
        let to_switch = smooth(seg(p, 8.0, 34.0));
        let to_grid = smooth(seg(p, 70.0, 86.0));
        let press = if p < 34.0 {
            1.0
        } else if p < 38.0 {
            1.0 - 0.15 * smooth(seg(p, 34.0, 38.0))
        } else if p < 42.0 {
            0.85 + 0.15 * smooth(seg(p, 38.0, 42.0))
        } else {
            1.0
        };
        let pointer_opacity = if p < 8.0 {
            smooth(seg(p, 0.0, 8.0))
        } else if p < 86.0 {
            1.0
        } else {
            1.0 - smooth(seg(p, 86.0, 94.0))
        };
        stage = stage.child(
            at(
                380. + 104. * to_switch - 56. * to_grid + 2. * (1. - press),
                192. - 128. * to_switch + 86. * to_grid + 2. * (1. - press),
            )
            .w(px(16. * press))
            .h(px(20. * press))
            .opacity(pointer_opacity)
            .child(img(pointer_image()).size_full()),
        );
        stage.into_any_element()
    }

    pub(super) fn render_onboarding(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.onboarding.as_ref().is_some_and(|o| o.anim.done(now)) {
            self.onboarding = None;
            // the next one due
            let weak = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |page, cx| page.due_onboarding(cx));
            });
        }
        let o = self.onboarding.as_ref()?;
        // the open / close and the recompilation stage's loop; the classics
        // steps are still pictures, with no frame to draw while they show
        // (and so is the loop under reduced motion: its first frame)
        let reduced = crate::components::gamification::reduced_motion();
        if o.anim.running(now) {
            window.request_animation_frame();
        } else if o.kind == Kind::Recompilations && !reduced {
            crate::pace::request_frame(window, RECOMP_STAGE_FRAME_INTERVAL);
        }
        let (title, art, heading, body): (SharedString, AnyElement, SharedString, SharedString) =
            match o.kind {
                Kind::Classics => {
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
                    (
                        tr("classics_onboarding.title"),
                        crate::components::cover::cover(image).into_any_element(),
                        tr(&format!("classics_onboarding.{heading}")),
                        tr(&format!("classics_onboarding.{body}")),
                    )
                }
                Kind::Recompilations => {
                    let p = if reduced {
                        0.0
                    } else {
                        (o.started.elapsed().as_millis() % 6000) as f32 / 60.0
                    };
                    (
                        tr("recompilation_onboarding.title"),
                        div()
                            .size_full()
                            .flex()
                            .justify_center()
                            .child(Self::recomp_stage(p))
                            .into_any_element(),
                        tr("recompilation_onboarding.heading"),
                        tr("recompilation_onboarding.body"),
                    )
                }
            };
        let footer = self.onboarding_footer(o, cx);
        let content = div()
            .w(px(598.))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(195.))
                    .bg(hex(0x070707))
                    .overflow_hidden()
                    .child(art),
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
                                    .child(heading),
                            )
                            .child(
                                div()
                                    .line_height(px(21.))
                                    .letter_spacing(px(0.14))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(body),
                            ),
                    )
                    .child(footer),
            )
            .into_any_element();
        let o = self.onboarding.as_ref()?;
        let weak = cx.entity().downgrade();
        let frame = modal_frame(
            "catalogue-onboarding",
            ModalSpec {
                title,
                description: None,
                large: false,
                no_padding: true,
                count: None,
            },
            &o.anim,
            now,
            content,
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_onboarding(false, cx));
            },
        );
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            frame,
        ))
    }
}

/// The stage's pointer (M1.5 1.5v14.2l3.9-3.6 2.6 6 2.3-1-2.6-5.9h5.4z).
fn pointer_image() -> std::sync::Arc<gpui::Image> {
    thread_local! {
        static POINTER: std::sync::Arc<gpui::Image> = std::sync::Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Svg,
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="20" viewBox="0 0 16 20"><path d="M1.5 1.5v14.2l3.9-3.6 2.6 6 2.3-1-2.6-5.9h5.4z" fill="#f5f5f5" stroke="#0d0d0d" stroke-width="1.2" stroke-linejoin="round"/></svg>"##.to_vec(),
        ));
    }
    POINTER.with(|p| p.clone())
}
