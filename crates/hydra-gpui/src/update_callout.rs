//! The callout under the title bar's update indicator (the update button
//! design's option C): once a downloaded update is ready, the menu surface
//! opens by itself under the indicator, once per version and run, with the
//! action in it: "Hydra 4.5.0 is ready", "Or it installs when you quit
//! Hydra", Restart now and Later.
//!
//! Not modal: a press anywhere else closes it and still does what it was
//! aimed at. It never takes the focus (typing in the search field goes on);
//! Escape closes it once Tab has reached its buttons. Later only closes it:
//! updates aren't optional, and the update still installs on the next quit,
//! the next start or a restart while Hydra waits in the tray
//! (`services::app_update`).
//!
//! Spacing, which every language has to fit: the menu box (radius 10, a 4px
//! inset) with 10px more inside, so the text sits 14px from its edge. It is
//! as wide as its words between 240 and 320px; longer text wraps, nothing
//! is cut. 4px from the title to the line under it, 12px to the buttons, 8px
//! between them; the buttons (small: 28px, 10px sides) wrap to a second row
//! when the pair is wider than the box. Motion: the menu's (140ms in, 90ms
//! out), none under reduced motion and on software rendering.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, FontWeight, Global, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Render, Size, Styled, Window,
    canvas, div, prelude::*, px,
};

use crate::components::button::{ButtonTheme, button};
use crate::components::menu_surface::{self, Align, Motion};
use crate::services::app_update::{self, Phase};
use crate::theme::{self, hex};

const MIN_WIDTH: f32 = 240.0;
const MAX_WIDTH: f32 = 320.0;
/// Inside the menu box's own 4px inset.
const PADDING: f32 = 10.0;
const TITLE_SIZE: f32 = 13.0;
const TITLE_LINE: f32 = 18.0;
const BODY_SIZE: f32 = 12.0;
const BODY_LINE: f32 = 18.0;
const BODY_COLOR: u32 = 0xa4a7b1;
const TITLE_GAP: f32 = 4.0;
const ACTIONS_GAP: f32 = 12.0;
const BUTTON_GAP: f32 = 8.0;

thread_local! {
    /// The indicator's bounds, from its last frame (window coordinates).
    static ANCHOR: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
}

/// The indicator's place, set by the indicator while it paints.
pub fn set_anchor(bounds: Bounds<Pixels>) {
    ANCHOR.with(|a| a.set(Some(bounds)));
}

struct Open {
    version: String,
    motion: Motion,
    /// The box's measured size (placement needs it; the first frame hides).
    size: Rc<Cell<Option<Size<Pixels>>>>,
}

pub struct UpdateCallout {
    open: Option<Open>,
    /// The version it opened for this run: it opens once per version.
    offered: Option<String>,
    focus: FocusHandle,
}

struct CalloutGlobal(Entity<UpdateCallout>);

impl Global for CalloutGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| UpdateCallout {
        open: None,
        offered: None,
        focus: cx.focus_handle(),
    });
    cx.set_global(CalloutGlobal(entity));
}

/// The layer the shell draws at window level.
pub fn entity(cx: &App) -> Option<Entity<UpdateCallout>> {
    cx.try_global::<CalloutGlobal>().map(|g| g.0.clone())
}

/// Opens the callout for `version`, unless it already opened for it.
pub fn offer(version: &str, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |c, cx| {
        if c.offered.as_deref() == Some(version) {
            return;
        }
        c.offered = Some(version.to_string());
        let motion = if theme::reduced_motion() {
            Motion::shown()
        } else {
            Motion::opening(Instant::now())
        };
        c.open = Some(Open {
            version: version.to_string(),
            motion,
            size: Rc::new(Cell::new(None)),
        });
        cx.notify();
    });
}

/// The callout shows (the indicator keeps its pressed look under it).
pub fn is_open(cx: &App) -> bool {
    entity(cx).is_some_and(|e| {
        e.read(cx)
            .open
            .as_ref()
            .is_some_and(|o| !o.motion.closing())
    })
}

impl UpdateCallout {
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.open.as_mut().filter(|o| !o.motion.closing()) {
            if theme::reduced_motion() {
                self.open = None;
            } else {
                open.motion.close(Instant::now());
            }
            cx.notify();
        }
    }
}

impl Render for UpdateCallout {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.open.as_ref().is_some_and(|o| o.motion.finished(now)) {
            self.open = None;
        }
        // the update went away (withdrawn, installing): so does the callout
        let ready = app_update::entity(cx).is_some_and(|e| {
            matches!(&e.read(cx).phase, Phase::Ready { version }
                if self.open.as_ref().is_some_and(|o| &o.version == version))
        });
        if !ready {
            self.open = None;
        }
        let (Some(open), Some(anchor)) = (self.open.as_ref(), ANCHOR.with(Cell::get)) else {
            return div().into_any_element();
        };
        let closing = open.motion.closing();
        let t = open.motion.value(now);
        if open.motion.running(now) {
            window.request_animation_frame();
        }
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let size = open.size.get();
        let measured = size.is_some();
        let (mw, mh) = size.map_or((MIN_WIDTH, 0.0), |s| {
            (f32::from(s.width), f32::from(s.height))
        });
        let place = menu_surface::below_trigger(anchor, mw, mh, Align::Start, vw, vh);
        let size_cell = open.size.clone();

        let title = crate::app::tr_with(
            "header.update_ready_version",
            &[("version", open.version.clone().into())],
        );
        let body = crate::app::tr("header.update_installs_on_quit");
        let restart = button("update-callout-restart", ButtonTheme::Primary)
            .small(true)
            .label(crate::app::tr("header.update_restart_now"))
            .on_click(cx.listener(|c: &mut UpdateCallout, _, _, cx| {
                c.close(cx);
                app_update::restart(cx);
            }));
        let later = button("update-callout-later", ButtonTheme::Outline)
            .small(true)
            .label(crate::app::tr("header.update_later"))
            .on_click(cx.listener(|c: &mut UpdateCallout, _, _, cx| c.close(cx)));

        let content = div()
            .flex()
            .flex_col()
            .gap(px(ACTIONS_GAP))
            .p(px(PADDING))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(TITLE_GAP))
                    .child(
                        div()
                            .text_size(px(TITLE_SIZE))
                            .line_height(px(TITLE_LINE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(BODY_SIZE))
                            .line_height(px(BODY_LINE))
                            .text_color(hex(BODY_COLOR))
                            .child(body),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(BUTTON_GAP))
                    .child(restart)
                    .child(later),
            );

        let callout = menu_surface::surface(
            "update-callout",
            if measured { t } else { 0.0 },
            closing,
            place.origin,
        )
        .absolute()
        .left(px(place.x))
        .top(px(place.y))
        .min_w(px(MIN_WIDTH))
        .max_w(px(MAX_WIDTH.min(vw - 2.0 * menu_surface::MARGIN)))
        .when(!closing, |d| {
            d.occlude()
                .track_focus(&self.focus)
                .on_key_down(
                    cx.listener(|c: &mut UpdateCallout, ev: &KeyDownEvent, _, cx| {
                        if ev.keystroke.key == "escape" {
                            c.close(cx);
                            cx.stop_propagation();
                        }
                    }),
                )
                // not modal: the press still goes where it was aimed
                .on_mouse_down_out(cx.listener(|c: &mut UpdateCallout, _, _, cx| c.close(cx)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        })
        .child(content)
        .child(
            canvas(
                move |b, _, _| {
                    if size_cell.get() != Some(b.size) {
                        size_cell.set(Some(b.size));
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
        if !measured {
            // placed once its size is known (the next frame)
            window.request_animation_frame();
            cx.notify();
        }
        div()
            .id("update-callout-layer")
            .absolute()
            .inset_0()
            .child(callout)
            .into_any_element()
    }
}
