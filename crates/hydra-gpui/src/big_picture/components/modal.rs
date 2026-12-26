//! A dialog over a backdrop, with its own navigation layer (the focus stays
//! inside and goes back to the opener when it closes), a title, a
//! description, a close button and the body.
//!
//! Motion: the dialog enters from opacity 0, y 24, scale 0.96 and leaves to
//! opacity 0, y 16, scale 0.98, 220ms cubic-bezier(0.22, 1, 0.36, 1); the
//! backdrop fades over 200ms ease-in-out.
//! B (and Escape, through the back action) closes it; a press outside does
//! too unless `close_on_backdrop` is off.

use std::time::Instant;

use gpui::{
    AnyElement, ElementTransform, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};

use super::{backdrop::backdrop, css, icon};
use crate::big_picture::motion::{Tween, ease_in_out};
use crate::big_picture::nav::{self, Handler, elements::Layer};
use crate::big_picture::theme;

thread_local! {
    static LAYER: std::cell::RefCell<Vec<AnyElement>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A modal drawn in the window's modal layer (z-index 10): over the page,
/// under the header (80) and the sidebar (99 / 100). Build it where the
/// opener renders; the root draws this frame's portals in that layer (a
/// window-sized box, so the backdrop covers the window).
pub fn layer_portal(el: AnyElement) {
    LAYER.with(|l| l.borrow_mut().push(el));
}

/// The frame's [`layer_portal`]s, in the order they were built.
pub(in crate::big_picture) fn take_layer_portals() -> Vec<AnyElement> {
    LAYER.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

/// cubic-bezier(0.22, 1, 0.36, 1), the overlays' curve.
pub fn out_quint(t: f32) -> f32 {
    crate::theme::cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

/// `visible` and the exit: the dialog's tweens, and whether it is still
/// drawn while its exit plays.
#[derive(Clone)]
pub struct ModalMotion {
    visible: bool,
    opacity: Tween,
    y: Tween,
    scale: Tween,
    backdrop: Tween,
    /// Scrolls a body taller than the window ([`ModalStyle::follow_focus`]).
    scroll: gpui::ScrollHandle,
}

impl Default for ModalMotion {
    fn default() -> Self {
        Self::new()
    }
}

impl ModalMotion {
    pub fn new() -> Self {
        ModalMotion {
            visible: false,
            opacity: Tween::new(0., 220., out_quint),
            y: Tween::new(24., 220., out_quint),
            scale: Tween::new(0.96, 220., out_quint),
            backdrop: Tween::new(0., 200., ease_in_out),
            scroll: gpui::ScrollHandle::new(),
        }
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    /// `visible` changed: enter from `initial`, or play `exit`.
    pub fn set_visible(&mut self, visible: bool, now: Instant) {
        if visible == self.visible {
            return;
        }
        self.visible = visible;
        if visible {
            self.opacity.animate(0., 1., now);
            self.y.animate(24., 0., now);
            self.scale.animate(0.96, 1., now);
            self.backdrop.animate(0., 1., now);
            self.scroll.set_offset(gpui::Point::default());
        } else {
            self.opacity.set(0., now);
            self.y.set(16., now);
            self.scale.set(0.98, now);
            self.backdrop.set(0., now);
        }
    }

    /// Present, or playing its exit.
    pub fn mounted(&self, now: Instant) -> bool {
        self.visible || self.running(now)
    }

    /// The dialog's opacity, `y`, `scale` and the backdrop's fade now.
    pub fn opacity(&self, now: Instant) -> f32 {
        self.opacity.value(now)
    }

    pub fn y(&self, now: Instant) -> f32 {
        self.y.value(now)
    }

    pub fn scale(&self, now: Instant) -> f32 {
        self.scale.value(now)
    }

    pub fn backdrop(&self, now: Instant) -> f32 {
        self.backdrop.value(now)
    }

    pub fn exiting(&self, now: Instant) -> bool {
        !self.visible && self.running(now)
    }

    /// Hidden at once, no exit (for an opener that stops drawing the modal
    /// once it is hidden, as the library's settings wrapper does).
    pub fn hide_now(&mut self) {
        self.visible = false;
        self.opacity.jump(0.);
        self.y.jump(16.);
        self.scale.jump(0.98);
        self.backdrop.jump(0.);
    }

    pub fn running(&self, now: Instant) -> bool {
        self.opacity.running(now)
            || self.y.running(now)
            || self.scale.running(now)
            || self.backdrop.running(now)
    }
}

/// The dialog's look, with a page's overrides of it and of the backdrop.
#[derive(Clone)]
pub struct ModalStyle {
    /// The width it asks for (`min(100%, 42rem)` by default).
    pub width: f32,
    pub background: Rgba,
    pub border: Rgba,
    pub radius: f32,
    /// The header's padding (top, right, bottom, left).
    pub header_padding: (f32, f32, f32, f32),
    pub title_size: f32,
    pub title_opacity: f32,
    pub description_size: f32,
    /// None: `line-height: normal`.
    pub description_line_height: Option<f32>,
    /// The content's padding (top, right, bottom, left).
    pub content_padding: (f32, f32, f32, f32),
    pub divider: bool,
    /// The backdrop's blur radius.
    pub backdrop_blur: Option<f32>,
    /// The header's back button before the title (kept here, with
    /// a default, so `Modal`'s literals stay as they are).
    pub on_back: Option<Handler>,
    /// The title's `text-shadow: 0 0 20px var(--background)` (the default;
    /// None leaves it out).
    pub title_shadow: Option<gpui::TextShadow>,
    /// Drawn in the header in place of the title (the slot is taken once
    /// per render).
    pub header_content: Option<std::rc::Rc<std::cell::Cell<Option<AnyElement>>>>,
    /// A page's fixed height for the dialog (still capped by the
    /// max-height).
    pub height: Option<f32>,
    /// The close button's distance from the corner and the divider's from
    /// the sides.
    pub inset: f32,
    /// The body scrolls to the focused item when it is taller than the
    /// window.
    pub follow_focus: bool,
}

/// The modal titles' `text-shadow: 0 0 20px var(--background)`.
pub fn title_shadow() -> gpui::TextShadow {
    gpui::TextShadow::new(px(0.), px(0.), px(20.), theme::background())
}

impl ModalStyle {
    /// Another `text-shadow` on the title, or none.
    pub fn title_shadow(mut self, shadow: Option<gpui::TextShadow>) -> Self {
        self.title_shadow = shadow;
        self
    }
}

impl Default for ModalStyle {
    fn default() -> Self {
        let p = theme::spacing(6.);
        ModalStyle {
            width: 672.,
            background: theme::background(),
            border: theme::secondary(),
            radius: theme::spacing(3.),
            header_padding: (p, p, p, p),
            title_size: 16.,
            title_opacity: 0.8,
            description_size: 14.,
            description_line_height: None,
            content_padding: (p, p, p, p),
            divider: true,
            backdrop_blur: None,
            on_back: None,
            title_shadow: Some(title_shadow()),
            header_content: None,
            height: None,
            inset: p,
            follow_focus: false,
        }
    }
}

pub struct Modal {
    /// The navigation layer's id (stable for one modal).
    pub layer_id: String,
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub initial_focus_id: Option<String>,
    pub on_close: Handler,
    pub close_on_backdrop: bool,
    pub close_on_b: bool,
    pub busy: bool,
    pub style: ModalStyle,
    /// The header's cover image, drawn first in the header under the title
    /// (`modals::modal_cover::render` builds it). None draws no cover.
    pub cover_image: Option<AnyElement>,
}

impl Modal {
    /// The portal: build it where the opener renders (its focus items
    /// register in order), draw it over the window. `body` builds the
    /// content inside the modal's layer.
    pub fn render(
        self,
        motion: &ModalMotion,
        window: &mut Window,
        body: impl FnOnce(&mut Window) -> AnyElement,
    ) -> Option<AnyElement> {
        let body = |window: &mut Window| super::copy_size::standard(|| body(window));
        let now = Instant::now();
        if !motion.mounted(now) {
            return None;
        }
        if motion.running(now) {
            window.request_animation_frame();
        }
        if crate::big_picture::dev::trace_on("modal") {
            let id = &self.layer_id;
            crate::big_picture::dev::trace("modal", &format!("{id} opacity"), motion.opacity(now));
            crate::big_picture::dev::trace("modal", &format!("{id} y"), motion.y(now));
            crate::big_picture::dev::trace("modal", &format!("{id} scale"), motion.scale(now));
            crate::big_picture::dev::trace(
                "modal",
                &format!("{id} backdrop"),
                motion.backdrop(now),
            );
        }
        let exiting = motion.exiting(now);
        let style = self.style.clone();
        let pointer = nav::pointer_events();
        let layer_id = self.layer_id.clone();
        let on_close = self.on_close.clone();

        Some(nav::elements::without_region(|| {
            // B closes the top-most modal; swallowed while
            // it leaves or is busy
            let mut actions = ScreenActions::default();
            if exiting || (motion.visible() && self.busy) {
                actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(|_, _| {})));
            } else if motion.visible() && self.close_on_b {
                let on_close = on_close.clone();
                let layer = layer_id.clone();
                actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
                    move |window, cx| {
                        if nav::active_layer_id().as_deref() == Some(layer.as_str()) {
                            (on_close.0)(window, cx);
                        }
                    },
                )));
            }
            nav::screen_actions(format!("modal-back-{layer_id}"), actions);

            let mut layer = Layer::new(layer_id.clone()).generated();
            if let Some(initial) = &self.initial_focus_id {
                layer = layer.initial_focus(initial.clone());
            }
            let scroll_id = format!("modal-scroll-{layer_id}");
            let content = layer.scope(|| {
                if style.follow_focus {
                    nav::elements::in_dialog_scroll(&scroll_id, || body(window))
                } else {
                    body(window)
                }
            });

            // the back button's translateX(-2px) on hover, 200ms ease-in-out
            let back_shift = super::fx::level(
                "modal-header-back-shift",
                pointer && super::fx::hovered("modal-header-back"),
                200.,
                crate::big_picture::motion::css_ease_in_out,
                window,
            ) * -2.;
            let (ht, hr, hb, hl) = style.header_padding;
            let (ct, cr, cb, cl) = style.content_padding;
            let close = {
                let on_close = on_close.clone();
                div()
                    .id("modal-close")
                    .absolute()
                    .right(px(style.inset))
                    .top(px(style.inset))
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.5)
                    .transitions(|t| t.opacity(css(200, crate::theme::ease_in_out)))
                    .child(icon("x", 24., theme::text()))
                    .when(pointer, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.opacity(1.))
                            .on_click(move |_, window, cx| (on_close.0)(window, cx))
                    })
            };
            let header_content = style.header_content.as_ref().and_then(|slot| slot.take());
            let header = div()
                .relative()
                .flex()
                .flex_col()
                .flex_none()
                .overflow_hidden()
                .pt(px(ht))
                .pr(px(hr))
                .pb(px(hb))
                .pl(px(hl))
                .gap(px(theme::spacing(2.)))
                .children(self.cover_image)
                .map(|d| match header_content {
                    // the header content takes the title's place
                    Some(content) => d.child(div().flex().items_center().child(content)),
                    None => d.child(
                        // the title, bold
                        div()
                            .flex()
                            .items_center()
                            .gap(px(theme::SPACING_UNIT))
                            .opacity(style.title_opacity)
                            .text_size(px(style.title_size))
                            .line_height(theme::normal_line_height(style.title_size))
                            .font_weight(FontWeight::BOLD)
                            .when_some(style.title_shadow, |d, shadow| d.text_shadow(shadow))
                            .children(
                                style
                                    .on_back
                                    .clone()
                                    .map(|back| back_button(back, pointer, back_shift)),
                            )
                            .child(self.title.clone()),
                    ),
                })
                .children(self.description.clone().map(|description| {
                    // drawn grayscale, also over an opaque cover
                    div()
                        .grayscale_text()
                        .text_color(theme::text_secondary())
                        .text_size(px(style.description_size))
                        .line_height(match style.description_line_height {
                            Some(lh) => px(lh),
                            None => theme::normal_line_height(style.description_size),
                        })
                        .child(description)
                }))
                .child(close);
            // the content's `flex: 1`: its 0% basis resolves only against a
            // dialog of definite height; in one that only has a max-height
            // the body is sized indefinitely, the basis falls back to the
            // content's height, and a height-limited dialog shrinks the 1px
            // divider (min-height auto: 0) with the content, each by its
            // share of the bases (0.36px left of the divider in the file
            // explorer at 1280x720)
            let content_basis = if style.height.is_some() {
                gpui::relative(0.).into()
            } else {
                gpui::Length::Auto
            };
            let body = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .when(style.divider, |d| {
                    d.child(
                        div()
                            .h(px(1.))
                            .flex_shrink(1.)
                            .min_h(px(0.))
                            .mx(px(style.inset))
                            .bg(crate::big_picture::theme::white(0.1)),
                    )
                })
                .child(
                    div()
                        .id("modal-content")
                        .flex_grow(1.)
                        .flex_shrink(1.)
                        .flex_basis(content_basis)
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .when(style.follow_focus, |d| d.track_scroll(&motion.scroll))
                        .pt(px(ct))
                        .pr(px(cr))
                        .pb(px(cb))
                        .pl(px(cl))
                        .child(content),
                )
                .when(style.follow_focus, |d| {
                    d.child(nav::elements::tracked_scroll_probe(
                        &scroll_id,
                        &motion.scroll,
                    ))
                });

            let opacity = motion.opacity.value(now);
            // max-height: min(100%, calc(100vh - 4rem)) inside the 12px padding
            let viewport_h = f32::from(window.viewport_size().height);
            let max_h = (viewport_h - 64.).min(viewport_h - theme::spacing(6.));
            let aside = div()
                .id(gpui::SharedString::from(format!("modal-{layer_id}")))
                .relative()
                .flex()
                .flex_col()
                .overflow_hidden()
                .w(px(style.width))
                .max_w_full()
                .max_h(px(max_h))
                .when_some(style.height, |d, h| d.h(px(h)))
                .rounded(px(style.radius))
                .bg(style.background)
                .border_1()
                .border_color(style.border)
                .text_color(theme::text())
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(24.), crate::big_picture::theme::black(0.55))
                        .blur_radius(px(80. / 2.)),
                ])
                .opacity(opacity)
                .when(opacity < 1., |d| d.opacity_group())
                .transform(
                    ElementTransform::translate(px(0.), px(motion.y.value(now)))
                        .then_scale(motion.scale.value(now)),
                )
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(header)
                .child(body);

            let close_on_backdrop = self.close_on_backdrop && motion.visible();
            backdrop(motion.backdrop.value(now), style.backdrop_blur)
                .id(gpui::SharedString::from(format!("backdrop-{layer_id}")))
                // a press outside the dialog
                .when(close_on_backdrop, |d| {
                    let on_close = on_close.clone();
                    let layer = layer_id.clone();
                    d.on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                        if nav::active_layer_id().as_deref() == Some(layer.as_str()) {
                            (on_close.0)(window, cx);
                        }
                    })
                })
                // the dialog takes the pointer over everything behind it
                .occlude()
                .child(aside)
                .into_any_element()
        }))
    }
}

/// The header's back button: a plain button (no focus item), the 20px
/// arrow at 0.8 (inside the title's own opacity); hover: 1 and
/// `translateX(-2px)`, 200ms ease-in-out.
fn back_button(on_back: Handler, pointer: bool, shift: f32) -> gpui::Stateful<gpui::Div> {
    let el = div()
        .id("modal-header-back")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .p(px(theme::SPACING_UNIT))
        .rounded(px(theme::spacing(1.5)))
        .opacity(0.8)
        .transitions(|t| t.opacity(css(200, crate::theme::ease_in_out)))
        .when(shift != 0., |d| {
            d.transform(gpui::ElementTransform::translate(px(shift), px(0.)))
        })
        .child(icon("arrow-left", 20., theme::text()))
        .when(pointer, |d| {
            d.cursor_pointer()
                .hover(|s| s.opacity(1.))
                .on_click(move |_, window, cx| (on_back.0)(window, cx))
        });
    super::fx::track_hover(el, "modal-header-back")
}
