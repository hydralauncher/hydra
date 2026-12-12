//! What the window shows instead of the app after a page panicked
//! (`services::error_screen` restarts the app on it).
//!
//! The whole window, scrolling (overflow-y auto), its content centered
//! with 32px around it over a gradient from `DARK_BACKGROUND` (bottom half)
//! to `BACKGROUND` (top). A column at most 640px wide, centered, 16px
//! apart: the alert icon (48, muted at .8), the 24px title, the
//! description in body color, the message in the mono font (14px, muted),
//! "ORIGIN" (muted at .5, 8px off, .05em apart) and the origin (12px), the
//! stack in a dark box (at most 240px, scrolling, 16px padding, 1px
//! border, radius 8, 12px monospace, pre-wrap), then Restart (primary, the
//! sync icon) and Copy error ("Copied" for 2s) 8px apart and 8px further
//! down. The backtrace names the render functions. The text isn't
//! selectable (user-select: text).
//!
//! On Windows the caption buttons stay over it; frameless Linux shows none.

use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, Entity, FontWeight, Global,
    InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowControlArea, div, linear_color_stop,
    linear_gradient, prelude::*, px, svg,
};

use crate::app::tr;
use crate::assets::icon;
use crate::components::scroll_area::Thumb;
use crate::components::smooth_wheel::SmoothWheel;
use crate::components::{ButtonTheme, button};
use crate::services::error_screen::{self, Report};
use crate::theme::{self, hex};

pub struct ErrorFallback {
    report: Report,
    copied: bool,
    /// The page (.error-fallback, overflow-y auto).
    page: ScrollHandle,
    /// The stack's box (overflow auto) and its 9px scrollbar.
    stack: ScrollHandle,
    wheel: SmoothWheel,
    thumb: Thumb,
    /// Frames drawn: the stack's scrollbar needs its box laid out once.
    frames: u8,
}

struct ErrorFallbackGlobal(Entity<ErrorFallback>);

impl Global for ErrorFallbackGlobal {}

/// The screen while this run has an error report (the shell draws it
/// instead of the app; None after Restart).
pub fn screen(cx: &mut App) -> Option<AnyElement> {
    let report = error_screen::report()?;
    let entity = match cx.try_global::<ErrorFallbackGlobal>() {
        Some(global) => global.0.clone(),
        None => {
            log::error!(
                "Showing the error screen: {}{}",
                report.message,
                report
                    .origin
                    .as_ref()
                    .map(|o| format!(" ({o})"))
                    .unwrap_or_default()
            );
            let entity = cx.new(|_| ErrorFallback {
                report,
                copied: false,
                page: ScrollHandle::new(),
                stack: ScrollHandle::new(),
                wheel: SmoothWheel::new(),
                thumb: Thumb::default(),
                frames: 0,
            });
            cx.set_global(ErrorFallbackGlobal(entity.clone()));
            entity
        }
    };
    Some(entity.into_any_element())
}

/// The mono font ("SFMono-Regular", "Menlo", "Consolas", "Liberation Mono",
/// else the default monospace): the first one this system has.
fn mono_font(window: &Window) -> SharedString {
    thread_local! {
        static FOUND: std::cell::RefCell<Option<SharedString>> = const { std::cell::RefCell::new(None) };
    }
    if let Some(found) = FOUND.with(|f| f.borrow().clone()) {
        return found;
    }
    let names = window.text_system().all_font_names();
    let found: SharedString = ["SFMono-Regular", "Menlo", "Consolas", "Liberation Mono"]
        .into_iter()
        .find(|family| names.iter().any(|n| n == family))
        .unwrap_or_else(default_monospace)
        .into();
    FOUND.with(|f| *f.borrow_mut() = Some(found.clone()));
    found
}

/// The default monospace face (the stack uses it).
fn default_monospace() -> &'static str {
    theme::monospace()
}

impl ErrorFallback {
    /// The payload on the clipboard, "Copied" for 2s.
    fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.report.copy_text()));
        self.copied = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2000))
                .await;
            let _ = this.update(cx, |f, cx| {
                f.copied = false;
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for ErrorFallback {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.frames < 2 {
            self.frames += 1;
            window.request_animation_frame();
        }
        let mono = mono_font(window);
        let report = &self.report;

        if let Some(to) = self.thumb.take_pending() {
            self.stack.set_offset(gpui::point(px(0.), px(-to)));
        }
        let max = f32::from(self.stack.max_offset().y).max(0.0);
        let track = f32::from(self.stack.bounds().size.height);
        let offset = (-f32::from(self.stack.offset().y)).clamp(0.0, max);
        let overflows = max > 0.5 && track > 0.0;
        let stack = (!report.stack.is_empty()).then(|| {
            div()
                .relative()
                .w_full()
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .bg(hex(theme::DARK_BACKGROUND))
                .overflow_hidden()
                .child(
                    div()
                        .id("error-fallback-stack")
                        // max-height 240 with the border inside
                        .max_h(px(238.))
                        .overflow_y_scroll()
                        .track_scroll(&self.stack)
                        .p(px(16.))
                        .when(overflows, |d| d.pr(px(16. + 9.)))
                        .text_left()
                        .font_family(default_monospace())
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .child(SharedString::from(report.stack.clone())),
                )
                .child(self.wheel.layer(self.stack.clone()))
                .when(overflows, |d| {
                    d.child(div().absolute().top_0().right_0().child(
                        crate::components::scroll_area::scrollbar(
                            track,
                            track + max,
                            offset,
                            max,
                            self.thumb.clone(),
                        ),
                    ))
                })
        });
        let origin = report.origin.clone().map(|origin| {
            div()
                .w_full()
                .font_family(mono.clone())
                .text_size(px(theme::SMALL_SIZE))
                .line_height(px(20.))
                .text_color(hex(theme::BODY))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_center()
                        .child(
                            div()
                                .mr(px(8.))
                                .text_color(theme::with_alpha(hex(theme::MUTED), 0.5))
                                // text-transform: uppercase; letter-spacing: .05em
                                .letter_spacing(px(0.05 * theme::SMALL_SIZE))
                                .child(tr("app.error_boundary_origin").to_uppercase()),
                        )
                        .child(origin),
                )
        });
        let restart = button("error-fallback-restart", ButtonTheme::Primary)
            .glyph("sync", 16.)
            .label(tr("app.error_boundary_restart"))
            .on_click(|_, _, cx| error_screen::restart(cx));
        let copy = button("error-fallback-copy", ButtonTheme::Outline)
            .label(if self.copied {
                tr("app.error_boundary_copied")
            } else {
                tr("app.error_boundary_copy_error")
            })
            .on_click(cx.listener(|f: &mut ErrorFallback, _, _, cx| f.copy(cx)));
        let content = div()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .max_w(px(640.))
            .w_full()
            .gap(px(16.))
            .child(
                svg()
                    .path(icon("alert-24"))
                    .size(px(48.))
                    .flex_none()
                    .text_color(theme::with_alpha(hex(theme::MUTED), 0.8)),
            )
            .child(
                div()
                    .text_size(px(24.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(tr("app.error_boundary_title")),
            )
            .child(
                div()
                    .line_height(px(20.))
                    .text_color(hex(theme::BODY))
                    .child(tr("app.error_boundary_description")),
            )
            .child(
                div()
                    .w_full()
                    .font_family(mono.clone())
                    .text_size(px(theme::BODY_SIZE))
                    .line_height(px(20.))
                    .text_color(hex(theme::MUTED))
                    .child(SharedString::from(report.message.clone())),
            )
            .children(origin)
            .children(stack)
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .mt(px(8.))
                    .child(restart)
                    .child(copy),
            );
        let native = crate::services::prefs::native_decorations();
        let maximized = window.is_maximized();
        div()
            .id("error-fallback")
            .relative()
            .size_full()
            .bg(linear_gradient(
                0.,
                linear_color_stop(hex(theme::DARK_BACKGROUND), 0.5),
                linear_color_stop(hex(theme::BACKGROUND), 1.),
            )
            .color_space(gpui::ColorSpace::Srgb))
            .child(
                div()
                    .id("error-fallback-page")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.page)
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(32.))
                    .child(content),
            )
            // the caption buttons stay over the page (macOS has its traffic
            // lights)
            .when(!native && cfg!(windows), |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .h(px(crate::shell::TITLE_BAR_HEIGHT))
                        .flex()
                        .child(crate::titlebar::caption_button(
                            "error-fallback-minimize",
                            "caption-minimize",
                            WindowControlArea::Min,
                            false,
                        ))
                        .child(crate::titlebar::caption_button(
                            "error-fallback-maximize",
                            if maximized {
                                "caption-restore"
                            } else {
                                "caption-maximize"
                            },
                            WindowControlArea::Max,
                            false,
                        ))
                        .child(crate::titlebar::caption_button(
                            "error-fallback-close",
                            "caption-close",
                            WindowControlArea::Close,
                            true,
                        )),
                )
            })
    }
}
