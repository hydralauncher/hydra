//! One toast at a time, 16px from the bottom right corner, sliding up and
//! fading in over 200ms (ease-in-out), the 5px bar running out over its
//! duration (3000ms by default), then sliding back down.
//! `toast::success` / `error` / `warning` from anywhere on the UI thread.

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Context, Entity, FontWeight, Global, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    Window, div, millis, prelude::*, px, svg,
};

use crate::assets::icon;
use crate::theme::{self, Tween, hex};

/// The toast's distance from the window's edges.
const MARGIN: f32 = 16.;

/// button.toast__close-button's theme slot.
const CLOSE: &str = crate::custom_theme::slot::TOAST_CLOSE;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Success,
    Error,
    Warning,
}

struct Shown {
    kind: Kind,
    title: SharedString,
    message: Option<SharedString>,
    duration: Duration,
    started: Instant,
    slide: Tween,
    closing: bool,
    /// when the exit began (it is removed 150ms in, mid-slide)
    closed_at: Option<Instant>,
}

pub struct Toasts {
    current: Option<Shown>,
    /// the Friends window's toast: as wide as the window, no 420px cap
    stretch: bool,
    /// the card's height, measured (the slide is translateY(100%))
    height: std::rc::Rc<std::cell::Cell<f32>>,
}

struct ToastGlobal(Entity<Toasts>);

impl Global for ToastGlobal {}

pub fn install(cx: &mut App) -> Entity<Toasts> {
    let entity = cx.new(|_| Toasts {
        current: None,
        stretch: false,
        height: Default::default(),
    });
    cx.set_global(ToastGlobal(entity.clone()));
    entity
}

/// The toast layer the shell draws over the window.
pub fn entity(cx: &App) -> Option<Entity<Toasts>> {
    cx.try_global::<ToastGlobal>().map(|g| g.0.clone())
}

/// A toast layer of a window of its own (the Friends window shows its
/// toasts while the main window is off screen).
pub fn new_layer(cx: &mut App) -> Entity<Toasts> {
    cx.new(|_| Toasts {
        current: None,
        stretch: true,
        height: Default::default(),
    })
}

pub fn show(
    kind: Kind,
    title: impl Into<SharedString>,
    message: Option<SharedString>,
    ms: u64,
    cx: &mut App,
) {
    let Some(entity) = cx.try_global::<ToastGlobal>().map(|g| g.0.clone()) else {
        return;
    };
    show_on(&entity, kind, title, message, ms, cx);
}

/// `show` on a given layer.
pub fn show_on(
    entity: &Entity<Toasts>,
    kind: Kind,
    title: impl Into<SharedString>,
    message: Option<SharedString>,
    ms: u64,
    cx: &mut App,
) {
    entity.update(cx, |t, cx| {
        let now = Instant::now();
        let mut slide = Tween::new(0.0, 200.0, theme::ease_in_out);
        slide.set(1.0, now);
        t.current = Some(Shown {
            kind,
            title: title.into(),
            message,
            duration: Duration::from_millis(ms),
            started: now,
            slide,
            closing: false,
            closed_at: None,
        });
        cx.notify();
    });
}

/// A toast's duration unless the caller gives one.
pub const DEFAULT_MS: u64 = 3000;

pub fn success(title: impl Into<SharedString>, cx: &mut App) {
    show(Kind::Success, title, None, DEFAULT_MS, cx);
}

pub fn error(title: impl Into<SharedString>, cx: &mut App) {
    show(Kind::Error, title, None, DEFAULT_MS, cx);
}

pub fn error_with(
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    ms: u64,
    cx: &mut App,
) {
    show(Kind::Error, title, Some(message.into()), ms, cx);
}

pub fn warning(title: impl Into<SharedString>, cx: &mut App) {
    show(Kind::Warning, title, None, DEFAULT_MS, cx);
}

/// Closes the shown toast early if it has this title (what it said is over).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn close_titled(title: &str, cx: &mut App) {
    let Some(entity) = entity(cx) else {
        return;
    };
    entity.update(cx, |t, cx| {
        if t.current
            .as_ref()
            .is_some_and(|s| s.title.as_ref() == title)
        {
            t.close(Instant::now());
            cx.notify();
        }
    });
}

impl Toasts {
    fn close(&mut self, now: Instant) {
        if let Some(s) = self.current.as_mut()
            && !s.closing
        {
            // it slides back down (0.2s, at full opacity) and is removed at 150ms
            s.closing = true;
            s.closed_at = Some(now);
            s.slide = Tween::new(s.slide.value(now), 200.0, theme::ease_in_out);
            s.slide.set(0.0, now);
        }
    }
}

impl Render for Toasts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let Some(s) = self.current.as_ref() else {
            return div().into_any_element();
        };
        let elapsed = now.duration_since(s.started);
        if !s.closing && elapsed >= s.duration {
            self.close(now);
        }
        let s = self.current.as_ref().unwrap();
        if s.closed_at
            .is_some_and(|at| now.duration_since(at) >= Duration::from_millis(150))
        {
            self.current = None;
            return div().into_any_element();
        }
        window.request_animation_frame();
        let t = s.slide.value(now);
        let progress = (1.0 - elapsed.as_secs_f32() / s.duration.as_secs_f32()).clamp(0.0, 1.0);
        let (glyph, color) = match s.kind {
            Kind::Success => ("check-circle-fill", theme::SUCCESS),
            Kind::Error => ("x-circle-fill", theme::DANGER),
            Kind::Warning => ("alert", theme::WARNING),
        };
        let size = window.viewport_size();
        // translateY(100%) -> 0: the card's own height; it fades in only
        let card_h = self.height.get().max(1.0);
        let opacity = if s.closing { 1.0 } else { t };
        let stretch = self.stretch;
        let height_cell = self.height.clone();
        let card = div()
            .id("toast")
            .absolute()
            .right(px(MARGIN))
            .bottom(px(MARGIN - card_h * (1.0 - t)))
            .map(|d| {
                if stretch {
                    d.left(px(MARGIN))
                } else {
                    d.max_w(px(420.))
                }
            })
            .when(opacity < 0.999, |d| d.opacity(opacity))
            .child(
                gpui::canvas(
                    move |b, _, _| height_cell.set(f32::from(b.size.height)),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .rounded(px(4.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .map(|d| crate::custom_theme::apply::surface(d, crate::custom_theme::slot::TOAST, 4.))
            // div.toast's own padding and gap, around .toast__content's 16px
            .map(|d| {
                crate::custom_theme::apply::boxed(
                    d,
                    crate::custom_theme::slot::TOAST,
                    crate::custom_theme::apply::BoxProps::INNER,
                )
            })
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                svg()
                                    .path(icon(glyph))
                                    .size(px(16.))
                                    .flex_none()
                                    .text_color(hex(color)),
                            )
                            // flex: 1 with min-width 0: a long title wraps
                            // inside the 420px card instead of pushing it
                            // (and the X) off the window
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::BODY))
                                    .map(|d| {
                                        crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::TOAST_TITLE,
                                        )
                                    })
                                    .child(s.title.clone()),
                            )
                            .child(
                                div()
                                    .id("toast-close")
                                    .group("toast-close")
                                    .flex_none()
                                    .cursor_pointer()
                                    // button.toast__close-button
                                    .map(|d| {
                                        crate::custom_theme::apply::with_hover(
                                            crate::custom_theme::apply::surface(d, CLOSE, 0.),
                                            CLOSE,
                                        )
                                    })
                                    .on_click(cx.listener(|t, _, _, cx| {
                                        t.close(Instant::now());
                                        cx.notify();
                                    }))
                                    // an svg paints only with its own text
                                    // color (the parent's isn't inherited):
                                    // without one the X was invisible
                                    .child(
                                        svg()
                                            .path(icon("x"))
                                            .size(px(16.))
                                            .text_color(
                                                crate::custom_theme::apply::icon_color(CLOSE)
                                                    .unwrap_or(hex(theme::BODY)),
                                            )
                                            .transitions(|t| {
                                                t.text_color(
                                                    millis(200).with_easing(theme::ease_in_out),
                                                )
                                            })
                                            .group_hover("toast-close", |st| {
                                                st.text_color(hex(theme::MUTED))
                                            }),
                                    ),
                            ),
                    )
                    .children(s.message.clone().map(|m| {
                        div()
                            .min_w_0()
                            .text_color(hex(theme::BODY))
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::TOAST_MESSAGE,
                                )
                            })
                            .child(m)
                    })),
            )
            .child(
                div()
                    // progress.toast__progress (its -webkit-progress-bar and
                    // -webkit-progress-value)
                    .h(px(5.))
                    .w_full()
                    .bg(crate::custom_theme::apply::pseudo_background(
                        crate::custom_theme::slot::TOAST_PROGRESS,
                        hydra_theme::State::Normal,
                        hydra_theme::PseudoElement::ProgressBar,
                    )
                    .unwrap_or(hex(theme::DARK_BACKGROUND)))
                    .child(
                        div().h_full().w(gpui::relative(progress)).bg(
                            crate::custom_theme::apply::pseudo_background(
                                crate::custom_theme::slot::TOAST_PROGRESS,
                                hydra_theme::State::Normal,
                                hydra_theme::PseudoElement::ProgressValue,
                            )
                            .unwrap_or(hex(theme::MUTED)),
                        ),
                    ),
            );
        let _ = size;
        div()
            .absolute()
            .inset_0()
            .child(crate::custom_theme::apply::animate(
                card,
                crate::custom_theme::slot::TOAST,
                "theme-anim-toast",
            ))
            .into_any_element()
    }
}
