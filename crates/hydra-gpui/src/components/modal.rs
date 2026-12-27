//! The modal and the confirmation modal.
//!
//! The backdrop: rgba(0,0,0,.7) and blur(2px) over the whole window, fading
//! in over 0.4s (from .5 / 0px) and out over 0.2s. The card: the background
//! color, radius 4, 1px border, 400..600px wide (800px large), scaling and
//! fading in over 0.2s cubic-bezier(.33,1,.68,1) from 0.5; the header has
//! the title, an optional description and the close X; the content pads
//! 24px 16px. Escape and a press on the backdrop close it.
//!
//! `dialogs::confirm` shows a confirmation from anywhere.

use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, FontWeight, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px, svg,
};

use crate::assets::icon;
use crate::components::{ButtonTheme, button};
use crate::theme::{self, Tween, black, hex};

fn scale_fade(t: f32) -> f32 {
    theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, t)
}

/// A modal's open/close progress: the card (0.2s) and the backdrop (0.4s in),
/// plus its content scroller (`.modal__content`): the animated wheel and
/// 9px scrollbar.
#[derive(Clone)]
pub struct ModalAnim {
    pub card: Tween,
    pub backdrop: Tween,
    pub closing: bool,
    pub scroll: ModalScroll,
}

/// The content scroller's handle, wheel easing and scrollbar thumb (all
/// shared: clones of a ModalAnim scroll the same content).
#[derive(Clone, Default)]
pub struct ModalScroll {
    pub handle: gpui::ScrollHandle,
    pub wheel: crate::components::smooth_wheel::SmoothWheel,
    pub thumb: crate::components::scroll_area::Thumb,
}

impl ModalAnim {
    pub fn opening() -> Self {
        let now = Instant::now();
        let mut card = Tween::new(0.0, 200.0, scale_fade);
        card.set(1.0, now);
        let mut backdrop = Tween::new(0.0, 400.0, theme::ease);
        backdrop.set(1.0, now);
        ModalAnim {
            card,
            backdrop,
            closing: false,
            scroll: ModalScroll::default(),
        }
    }

    pub fn close(&mut self) {
        if self.closing {
            return;
        }
        let now = Instant::now();
        self.closing = true;
        self.card = Tween::new(self.card.value(now), 200.0, scale_fade);
        self.card.set(0.0, now);
        // the backdrop fades out over 0.4s, as it came in
        self.backdrop = Tween::new(self.backdrop.value(now), 400.0, theme::ease);
        self.backdrop.set(0.0, now);
    }

    pub fn running(&self, now: Instant) -> bool {
        self.card.running(now) || self.backdrop.running(now)
    }

    /// Closed and finished animating: the caller drops the modal.
    pub fn done(&self, now: Instant) -> bool {
        self.closing && !self.running(now)
    }
}

const MODAL_TITLE_LINES: usize = 2;
/// How far, in px, the laid-out scroll extent may move from the one the
/// scrollbar was drawn with before the modal draws once more.
const SCROLL_EXTENT_SLACK: f32 = 0.5;

pub struct ModalSpec {
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub large: bool,
    /// The content keeps no padding (lists that run to the edges).
    pub no_padding: bool,
    /// A count pill after the title (the all badges / all friends modals).
    pub count: Option<SharedString>,
}

/// What a modal can add around its content: buttons in the header before
/// the X (a "view on the website" link), and a layer over the card that
/// doesn't scroll with the content (a floating bar; the card is its
/// positioned parent).
#[derive(Default)]
pub struct Extras {
    pub header_actions: Option<AnyElement>,
    pub overlay: Option<AnyElement>,
}

/// The backdrop and the card around `body`, at the animation's progress.
/// `on_close` runs for the X, Escape (focus is the caller's) and a press
/// on the backdrop.
pub fn modal_frame(
    id: impl Into<gpui::ElementId>,
    spec: ModalSpec,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    modal_frame_sized(id, spec, None, anim, now, body, on_close)
}

/// modal_frame with a fixed card width (`width` px; the file browser's 800 / 1200).
pub fn modal_frame_sized(
    id: impl Into<gpui::ElementId>,
    spec: ModalSpec,
    fixed_width: Option<f32>,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    modal_frame_full(
        id,
        spec,
        None,
        fixed_width,
        None,
        true,
        anim,
        now,
        body,
        on_close,
    )
}

/// modal_frame with a fixed card size: the content takes what the header
/// leaves.
#[allow(clippy::too_many_arguments)]
pub fn modal_frame_box(
    id: impl Into<gpui::ElementId>,
    spec: ModalSpec,
    width: f32,
    height: f32,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    modal_frame_full(
        id,
        spec,
        None,
        Some(width),
        Some(height),
        true,
        anim,
        now,
        body,
        on_close,
    )
}

/// modal_frame_box with [`Extras`].
#[allow(clippy::too_many_arguments)]
pub fn modal_frame_box_with(
    id: impl Into<gpui::ElementId>,
    spec: ModalSpec,
    width: f32,
    height: f32,
    extras: Extras,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    modal_frame_inner(
        id,
        spec,
        None,
        None,
        Some(width),
        Some(height),
        true,
        false,
        extras,
        anim,
        now,
        body,
        on_close,
    )
}

/// A custom header (`.modal__header--custom`: 8px above and below, the X
/// centered) at a fixed card size; the content keeps its padding but
/// doesn't scroll (the body scrolls itself; no bottom padding).
#[allow(clippy::too_many_arguments)]
pub fn modal_frame_custom(
    id: impl Into<gpui::ElementId>,
    header: AnyElement,
    width: f32,
    height: f32,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    modal_frame_full(
        id,
        ModalSpec {
            title: SharedString::default(),
            description: None,
            large: true,
            no_padding: false,
            count: None,
        },
        Some(header),
        Some(width),
        Some(height),
        true,
        anim,
        now,
        body,
        on_close,
    )
}

/// modal_frame without click-outside-to-close (a press on the backdrop
/// does nothing; the X still closes).
pub fn modal_frame_pinned(
    id: impl Into<gpui::ElementId>,
    spec: ModalSpec,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    modal_frame_full(id, spec, None, None, None, false, anim, now, body, on_close)
}

/// modal_frame_pinned with a fixed card width (`width` px): a body that
/// fills it can't stretch the card past it.
pub fn modal_frame_pinned_sized(
    id: impl Into<gpui::ElementId>,
    spec: ModalSpec,
    width: f32,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    modal_frame_full(
        id,
        spec,
        None,
        Some(width),
        None,
        false,
        anim,
        now,
        body,
        on_close,
    )
}

/// modal_frame whose description is an element (a guide link, say) instead
/// of `spec.description`'s text.
pub fn modal_frame_described(
    id: impl Into<gpui::ElementId>,
    spec: ModalSpec,
    description: AnyElement,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    modal_frame_inner(
        id,
        spec,
        None,
        Some(description),
        None,
        None,
        true,
        false,
        Extras::default(),
        anim,
        now,
        body,
        on_close,
    )
}

/// modal_frame for a setup modal (the recompilation install modal), whose
/// title is 16px, bold, in the muted color instead of the modal's own.
pub fn modal_frame_setup(
    id: impl Into<gpui::ElementId>,
    spec: ModalSpec,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    modal_frame_inner(
        id,
        spec,
        None,
        None,
        None,
        None,
        true,
        true,
        Extras::default(),
        anim,
        now,
        body,
        on_close,
    )
}

#[allow(clippy::too_many_arguments)]
fn modal_frame_full(
    id: impl Into<gpui::ElementId>,
    spec: ModalSpec,
    custom_header: Option<AnyElement>,
    fixed_width: Option<f32>,
    fixed_height: Option<f32>,
    outside_closes: bool,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    modal_frame_inner(
        id,
        spec,
        custom_header,
        None,
        fixed_width,
        fixed_height,
        outside_closes,
        false,
        Extras::default(),
        anim,
        now,
        body,
        on_close,
    )
}

#[allow(clippy::too_many_arguments)]
fn modal_frame_inner(
    id: impl Into<gpui::ElementId>,
    spec: ModalSpec,
    custom_header: Option<AnyElement>,
    description_element: Option<AnyElement>,
    fixed_width: Option<f32>,
    fixed_height: Option<f32>,
    outside_closes: bool,
    setup_title: bool,
    extras: Extras,
    anim: &ModalAnim,
    now: Instant,
    body: AnyElement,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let card_t = anim.card.value(now);
    let back_t = anim.backdrop.value(now);
    // fading in from rgba(0,0,0,.5)/0px to .7/2px; out to 0
    let (alpha, blur) = if anim.closing {
        (0.7 * back_t, 2.0 * back_t)
    } else {
        (0.5 + 0.2 * back_t, 2.0 * back_t)
    };
    // scaling and fading: .5 to 1 around the card's center (an element
    // transform: the card keeps its layout) with the opacity, on the same
    // eased progress.
    let scale = 0.5 + 0.5 * card_t;
    let close_x = on_close.clone();
    let close_backdrop = on_close.clone();
    let custom = custom_header.is_some();
    let Extras {
        header_actions,
        overlay,
    } = extras;
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        // .modal__header: padding 16px inside the card's 1px border
        // (`--custom`: padding-block 8px)
        .when(!custom, |d| d.pt(px(16.)).pb(px(16.)))
        .when(custom, |d| d.pt(px(8.)).pb(px(8.)))
        .px(px(16.))
        .border_b_1()
        .border_color(theme::border())
        .map(|d| {
            crate::custom_theme::apply::surface(d, crate::custom_theme::slot::MODAL_HEADER, 0.)
        })
        .map(|d| match custom_header {
            Some(content) => d.child(div().flex_1().min_w_0().child(content)),
            None => d.child(
                div()
                    // a long description wraps instead of pushing the X out
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                // the title: 16.38px, bold, body color (a
                                // setup modal's: 16px, the muted color)
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .line_clamp(MODAL_TITLE_LINES)
                                    .text_ellipsis()
                                    .text_size(px(if setup_title { 16. } else { 16.38 }))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(if setup_title {
                                        theme::MUTED
                                    } else {
                                        theme::BODY
                                    }))
                                    .map(|d| {
                                        crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::MODAL_TITLE,
                                        )
                                    })
                                    .child(spec.title),
                            )
                            .children(spec.count.map(|count| {
                                div()
                                    .h(px(25.))
                                    .min_w(px(24.))
                                    .px(px(8.))
                                    .rounded(px(6.))
                                    .bg(theme::white(0.1))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::white(0.7))
                                    .child(count)
                            })),
                    )
                    .children(
                        description_element
                            .or_else(|| spec.description.map(IntoElement::into_any_element))
                            .map(|d| {
                                div()
                                    .text_size(px(theme::BODY_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .map(|d| {
                                        crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::MODAL_DESCRIPTION,
                                        )
                                    })
                                    .child(d)
                            }),
                    ),
            ),
        })
        .children(header_actions.map(|actions| {
            div()
                .flex_none()
                .when(!custom, |d| d.self_start())
                .child(actions)
        }))
        .child(
            div()
                .id("modal-close")
                // .modal__close-button: Tab, Enter / Space, the ring
                .map(crate::components::focus::keyboard_button)
                .when(!custom, |d| d.self_start())
                // button.modal__close-button
                .relative()
                .map(|d| {
                    crate::custom_theme::apply::surface(
                        d,
                        crate::custom_theme::slot::MODAL_CLOSE,
                        4.,
                    )
                })
                .map(|d| {
                    crate::custom_theme::apply::transitions(
                        d,
                        crate::custom_theme::slot::MODAL_CLOSE,
                    )
                })
                .cursor_pointer()
                .hover(|s| {
                    crate::custom_theme::apply::hover(
                        s.opacity(0.75),
                        crate::custom_theme::slot::MODAL_CLOSE,
                    )
                })
                .on_click(move |_, window, cx| close_x(window, cx))
                .child(
                    // svg.modal__close-button-icon (its own color, else the button's)
                    svg()
                        .path(icon("x"))
                        .size(px(24.))
                        .text_color(
                            crate::custom_theme::apply::icon_color(
                                crate::custom_theme::slot::MODAL_CLOSE_ICON,
                            )
                            .or_else(|| {
                                crate::custom_theme::apply::icon_color(
                                    crate::custom_theme::slot::MODAL_CLOSE,
                                )
                            })
                            .unwrap_or(hex(theme::BODY)),
                        )
                        .map(|d| {
                            crate::custom_theme::apply::boxed(
                                d,
                                crate::custom_theme::slot::MODAL_CLOSE_ICON,
                                crate::custom_theme::apply::BoxProps::SIZE,
                            )
                        }),
                ),
        );
    let width = if spec.large { 800.0 } else { 0.0 };
    let id: gpui::ElementId = id.into();
    let card = div()
        .id("modal-card")
        .relative()
        .when_some(fixed_height, |d, h| d.h(px(h)))
        .flex()
        .flex_col()
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::BACKGROUND))
        .text_color(hex(theme::BODY))
        .map(|d| crate::custom_theme::apply::surface(d, crate::custom_theme::slot::MODAL, 4.))
        .overflow_hidden()
        .map(|d| {
            if let Some(w) = fixed_width {
                d.w(px(w))
            } else if spec.large {
                d.w(px(width))
            } else {
                d.min_w(px(400.)).max_w(px(600.))
            }
        })
        .max_h_full()
        .when(card_t < 0.999, |d| {
            d.opacity(card_t)
                .transform(gpui::ElementTransform::scale(scale))
        })
        .map(crate::overlay::block_presses)
        .child(header)
        // .modal__content: height 100%, scrolling, with the animated wheel
        // and its 9px scrollbar over the right edge
        .child({
            let scroll = anim.scroll.clone();
            if let Some(to) = scroll.thumb.take_pending() {
                scroll.handle.set_offset(gpui::point(px(0.), px(-to)));
            }
            let max = f32::from(scroll.handle.max_offset().y).max(0.0);
            let track = f32::from(scroll.handle.bounds().size.height);
            let offset = (-f32::from(scroll.handle.offset().y)).clamp(0.0, max);
            if custom {
                // a custom header's content (the screenshots modal): flex, no
                // scroll, no bottom padding
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .pt(px(24.))
                    .px(px(16.))
                    .child(body)
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("modal-content")
                            .flex_1()
                            .min_h_0()
                            .map(|d| {
                                crate::custom_theme::apply::surface(
                                    d,
                                    crate::custom_theme::slot::MODAL_CONTENT,
                                    0.,
                                )
                            })
                            .overflow_y_scroll()
                            .track_scroll(&scroll.handle)
                            // .modal__content: padding 24px 16px inside the card's border
                            .when(!spec.no_padding, |d| d.pt(px(24.)).pb(px(24.)).px(px(16.)))
                            .child(body),
                    )
                    .child(scroll.wheel.layer(scroll.handle.clone()))
                    .child({
                        // the scrollbar reads the last frame's layout: when this
                        // one changed the content's extent, draw once more
                        let handle = scroll.handle.clone();
                        gpui::canvas(
                            move |_, window, _| {
                                let laid_out = f32::from(handle.max_offset().y).max(0.0);
                                if (laid_out - max).abs() > SCROLL_EXTENT_SLACK {
                                    window.on_next_frame(|window, _| window.refresh());
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_0()
                    })
                    .when(max > 0.5 && track > 0.0, |d| {
                        d.child(div().absolute().top_0().right_0().child(
                            crate::components::scroll_area::scrollbar(
                                track,
                                track + max,
                                offset,
                                max,
                                scroll.thumb.clone(),
                            ),
                        ))
                    })
                    .into_any_element()
            }
        })
        .children(overlay);
    div()
        .id(id)
        .absolute()
        .inset_0()
        .map(crate::overlay::block_presses)
        .bg(black(alpha))
        .backdrop_blur(px(blur))
        .map(|d| crate::custom_theme::apply::base(d, crate::custom_theme::slot::BACKDROP))
        .p(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.default_global::<BackdropPresses>().0 += 1;
            if outside_closes {
                close_backdrop(window, cx)
            }
        })
        .child(crate::custom_theme::apply::animate(
            card,
            crate::custom_theme::slot::MODAL,
            "theme-anim-modal",
        ))
        .map(|d| {
            crate::custom_theme::apply::animate(
                d,
                crate::custom_theme::slot::BACKDROP,
                "theme-anim-backdrop",
            )
        })
}

// ---- the global confirmation modal ---------------------------------------

pub struct Confirm {
    pub title: SharedString,
    pub description: SharedString,
    pub confirm_label: SharedString,
    pub cancel_label: SharedString,
    pub danger: bool,
    /// The delete-game shape: the description under the title, an
    /// optional checkbox, Cancel then the action on the right.
    pub delete_layout: bool,
    /// A paragraph above the checkbox (the reset achievements notes).
    pub note: Option<SharedString>,
    /// An external link under the note: its label and URL.
    pub link: Option<(SharedString, &'static str)>,
    /// A checkbox above the buttons (unchecked when it opens).
    pub checkbox: Option<SharedString>,
    /// A hint under the checkbox, lined up with its label (12px, body color
    /// at 0.7).
    pub checkbox_hint: Option<SharedString>,
    /// The confirm button waits for the checkbox.
    pub require_checkbox: bool,
    /// Runs on the confirm button with the checkbox's state.
    pub on_confirm: Box<dyn FnOnce(bool, &mut Window, &mut App)>,
    /// The action runs while the dialog stays, busy (buttons disabled; the
    /// X, Escape and the backdrop do nothing) until `finish_confirm`.
    pub keep_open: bool,
    /// A press on the backdrop does nothing.
    pub pinned: bool,
    /// Runs when the dialog closes without confirming (Cancel, X, Escape,
    /// the backdrop).
    pub on_cancel: Option<Box<dyn FnOnce(&mut Window, &mut App)>>,
    /// A second action, between the other two buttons. Not a cancel.
    pub other: Option<(SharedString, Box<dyn FnOnce(&mut App)>)>,
}

impl Confirm {
    /// A confirmation: the description in the body, confirm then cancel.
    pub fn new(
        title: SharedString,
        description: SharedString,
        confirm_label: SharedString,
        cancel_label: SharedString,
        danger: bool,
        on_confirm: impl FnOnce(&mut Window, &mut App) + 'static,
    ) -> Self {
        Confirm {
            title,
            description,
            confirm_label,
            cancel_label,
            danger,
            delete_layout: false,
            note: None,
            link: None,
            checkbox: None,
            checkbox_hint: None,
            require_checkbox: false,
            on_confirm: Box::new(move |_, window, cx| on_confirm(window, cx)),
            keep_open: false,
            pinned: false,
            on_cancel: None,
            other: None,
        }
    }

    /// Stay open and busy while the action runs (Dialogs.busy); the
    /// action calls `finish_confirm` when it is done.
    pub fn keep_open(mut self) -> Self {
        self.keep_open = true;
        self
    }

    /// No click-outside-to-close; `on_cancel` runs when it closes without
    /// confirming.
    pub fn pinned_with_cancel(
        mut self,
        on_cancel: impl FnOnce(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.pinned = true;
        self.on_cancel = Some(Box::new(on_cancel));
        self
    }
}

/// The busy confirmation's work is done: it closes.
pub fn finish_confirm(cx: &mut App) {
    if let Some(entity) = entity(cx) {
        entity.update(cx, |d, cx| {
            d.busy = false;
            d.close(cx);
            // the action ran: not a cancel
            d.cancelled = false;
        });
    }
}

type DialogCallback = Box<dyn FnOnce(&mut Window, &mut App)>;
type IdleWaiter = Box<dyn FnOnce(&mut App)>;

pub struct Dialogs {
    current: Option<(Confirm, ModalAnim)>,
    on_closed: Option<Box<dyn FnOnce(&mut Window, &mut App)>>,
    /// The cancel of a confirmation another one replaced before it closed.
    replaced_cancels: Vec<DialogCallback>,
    /// Run once no confirmation is open (`when_idle`).
    idle_waiters: Vec<IdleWaiter>,
    checked: bool,
    /// A kept-open confirmation's action is running.
    busy: bool,
    /// The open confirmation is closing without its action (on_cancel runs).
    cancelled: bool,
    /// The confirm button's label while a kept-open action runs.
    busy_label: Option<SharedString>,
    focus: FocusHandle,
    /// what had the focus before the dialog took it
    opener: crate::components::focus::Opener,
}

/// How many presses a modal's backdrop has taken. The backdrop stops each
/// one (`overlay::block_presses`), so what closes on a press outside itself
/// and sits under the modal (the library's filters menu) compares this
/// before and after a press instead.
#[derive(Default)]
struct BackdropPresses(u64);

impl Global for BackdropPresses {}

pub fn backdrop_presses(cx: &App) -> u64 {
    cx.try_global::<BackdropPresses>().map_or(0, |p| p.0)
}

struct DialogsGlobal(Entity<Dialogs>);

impl Global for DialogsGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| Dialogs {
        current: None,
        on_closed: None,
        replaced_cancels: Vec::new(),
        idle_waiters: Vec::new(),
        checked: false,
        busy: false,
        cancelled: false,
        busy_label: None,
        focus: cx.focus_handle(),
        opener: Default::default(),
    });
    cx.set_global(DialogsGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<Dialogs>> {
    cx.try_global::<DialogsGlobal>().map(|g| g.0.clone())
}

/// A confirmation is open.
pub fn is_open(cx: &App) -> bool {
    entity(cx).is_some_and(|e| e.read(cx).current.is_some())
}

/// A kept-open confirmation's action is running (its dialog waits for
/// `finish_confirm`).
pub fn is_busy(cx: &App) -> bool {
    entity(cx).is_some_and(|e| e.read(cx).busy)
}

/// Runs `f` now when no confirmation is open, else once none is (another
/// confirmation opening meanwhile doesn't drop it, unlike `on_closed`).
pub fn when_idle(f: impl FnOnce(&mut App) + 'static, cx: &mut App) {
    if !is_open(cx) {
        cx.defer(f);
        return;
    }
    if let Some(entity) = entity(cx) {
        entity.update(cx, |d, _| d.idle_waiters.push(Box::new(f)));
    }
}

/// Runs once the open confirmation is gone (confirmed or not).
pub fn on_closed(f: impl FnOnce(&mut Window, &mut App) + 'static, cx: &mut App) {
    if let Some(entity) = entity(cx) {
        entity.update(cx, |d, _| d.on_closed = Some(Box::new(f)));
    }
}

/// Show a confirmation. `on_confirm` runs on the confirm button; the
/// dialog closes either way.
pub fn confirm(confirm: Confirm, cx: &mut App) {
    confirm_checked(confirm, false, cx);
}

/// `confirm` with the checkbox starting `checked`.
pub fn confirm_checked(confirm: Confirm, checked: bool, cx: &mut App) {
    if let Some(entity) = entity(cx) {
        entity.update(cx, |d, cx| {
            let replaced_unanswered = d
                .current
                .as_ref()
                .is_some_and(|(_, anim)| !anim.closing || d.cancelled);
            if let Some((mut replaced, _)) = d.current.take()
                && replaced_unanswered
                && let Some(cancel) = replaced.on_cancel.take()
            {
                d.replaced_cancels.push(cancel);
            }
            d.current = Some((confirm, ModalAnim::opening()));
            d.on_closed = None;
            d.checked = checked;
            d.busy = false;
            d.cancelled = false;
            d.busy_label = None;
            cx.notify();
        });
    }
}

/// `confirm` for a kept-open confirmation whose button reads `busy_label`
/// while its action runs.
pub fn confirm_with_busy_label(confirm: Confirm, busy_label: SharedString, cx: &mut App) {
    confirm_checked(confirm, false, cx);
    if let Some(entity) = entity(cx) {
        entity.update(cx, |d, _| d.busy_label = Some(busy_label));
    }
}

impl Dialogs {
    fn close(&mut self, cx: &mut Context<Self>) {
        // a busy confirmation closes only through finish_confirm
        if self.busy {
            return;
        }
        if let Some((_, anim)) = self.current.as_mut() {
            if !anim.closing {
                self.cancelled = true;
            }
            anim.close();
        }
        cx.notify();
    }
}

impl Render for Dialogs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.current.as_ref().is_some_and(|(_, a)| a.done(now)) {
            let finished = self.current.take();
            if std::mem::take(&mut self.cancelled)
                && let Some(f) = finished.and_then(|(mut c, _)| c.on_cancel.take())
            {
                window.defer(cx, f);
            }
            if let Some(f) = self.on_closed.take() {
                // outside this render: the callback may open another dialog
                window.defer(cx, f);
            }
        }
        for cancel in self.replaced_cancels.drain(..) {
            window.defer(cx, cancel);
        }
        if self.current.is_none() {
            for waiter in self.idle_waiters.drain(..) {
                window.defer(cx, move |_, cx| waiter(cx));
            }
        }
        let Some((c, anim)) = self.current.as_ref() else {
            let own = self.focus.clone();
            self.opener.give_back(&[&own], window, cx);
            return div().into_any_element();
        };
        if anim.running(now) {
            window.request_animation_frame();
        }
        if !self.focus.is_focused(window) && !anim.closing {
            self.opener.take(&self.focus, window, cx);
            window.focus(&self.focus, cx);
        }
        let weak = cx.entity().downgrade();
        let close = {
            let weak = weak.clone();
            move |_: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |d, cx| d.close(cx));
            }
        };
        let ok = button(
            "confirm-ok",
            if c.danger {
                ButtonTheme::Danger
            } else {
                ButtonTheme::Primary
            },
        )
        // .modal__content .button--{primary|danger}
        .theme_slot(if c.danger {
            crate::custom_theme::slot::MODAL_BUTTON_DANGER
        } else {
            crate::custom_theme::slot::MODAL_BUTTON_PRIMARY
        })
        .label(match &self.busy_label {
            Some(label) if self.busy => label.clone(),
            _ => c.confirm_label.clone(),
        })
        .disabled(self.busy || (c.require_checkbox && !self.checked))
        .on_click(cx.listener(|d: &mut Dialogs, _, window, cx| {
            let checked = d.checked;
            if d.busy || (d.current.as_ref().is_some_and(|(c, _)| c.require_checkbox) && !checked) {
                return;
            }
            if let Some((c, anim)) = d.current.as_mut()
                && !anim.closing
            {
                let action = std::mem::replace(&mut c.on_confirm, Box::new(|_, _, _| {}));
                if c.keep_open {
                    d.busy = true;
                } else {
                    anim.close();
                }
                // outside this update: the action may call back into Dialogs
                window.defer(cx, move |window, cx| action(checked, window, cx));
            }
            cx.notify();
        }));
        let cancel = button("confirm-cancel", ButtonTheme::Outline)
            .theme_slot(crate::custom_theme::slot::MODAL_BUTTON_OUTLINE)
            .label(c.cancel_label.clone())
            .disabled(self.busy)
            .on_click({
                let close = close.clone();
                move |_, window, cx| close(window, cx)
            });
        let other = c.other.as_ref().map(|(label, _)| {
            button("confirm-other", ButtonTheme::Outline)
                .theme_slot(crate::custom_theme::slot::MODAL_BUTTON_OUTLINE)
                .label(label.clone())
                .disabled(self.busy)
                .on_click(cx.listener(|d: &mut Dialogs, _, window, cx| {
                    if let Some((c, anim)) = d.current.as_mut()
                        && !anim.closing
                        && let Some((_, action)) = c.other.take()
                    {
                        anim.close();
                        window.defer(cx, move |_, cx| action(cx));
                    }
                    cx.notify();
                }))
        });
        let hint = c.checkbox_hint.clone();
        let checkbox = c.checkbox.clone().map(|label| {
            let check =
                crate::components::checkbox::checkbox("confirm-check", self.checked, label, false)
                    .on_click(cx.listener(|d: &mut Dialogs, _, _, cx| {
                        d.checked = !d.checked;
                        cx.notify();
                    }));
            div()
                .mb(px(16.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(check)
                .children(hint.map(|hint| {
                    // padding-left: 20px + the spacing unit (past the box)
                    div()
                        .pl(px(28.))
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(theme::with_alpha(hex(theme::BODY), 0.7))
                        .child(hint)
                }))
        });
        // the note (14px, line-height 1.5) and the link (#c0c1c7; only the
        // label takes the pointer and the underline)
        let note = c.note.clone().map(|note| {
            div()
                .mb(px(if c.link.is_some() { 12. } else { 16. }))
                .text_size(px(theme::BODY_SIZE))
                .line_height(px(theme::BODY_SIZE * 1.5))
                .text_color(hex(theme::BODY))
                .child(note)
        });
        let link = c.link.clone().map(|(label, url)| {
            div()
                .mb(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(theme::BODY_SIZE))
                .text_color(hex(0xc0c1c7))
                .child(
                    gpui::svg()
                        .path(crate::assets::icon("link-external"))
                        .size(px(16.))
                        .text_color(hex(0xc0c1c7)),
                )
                .child(
                    div()
                        .id("confirm-link")
                        .cursor_pointer()
                        .hover(|s| s.underline())
                        .on_click(move |_, _, _| crate::services::checkout::open_external(url))
                        .child(label),
                )
        });
        let body = if c.delete_layout {
            div()
                .flex()
                .flex_col()
                .children(note)
                .children(link)
                .children(checkbox)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .justify_end()
                        .items_center()
                        .gap(px(8.))
                        .child(cancel)
                        .child(ok),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .child(c.description.clone()),
                )
                .children(checkbox)
                // Cancel, then the action, at the end
                .child(
                    div()
                        .flex()
                        .self_end()
                        .gap(px(8.))
                        .child(cancel)
                        .children(other)
                        .child(ok),
                )
                .into_any_element()
        };
        let spec = ModalSpec {
            title: c.title.clone(),
            description: c
                .delete_layout
                .then(|| c.description.clone())
                .filter(|d| !d.is_empty()),
            large: false,
            no_padding: false,
            count: None,
        };
        let frame = if c.pinned {
            modal_frame_pinned("confirm-dialog", spec, anim, now, body, close)
        } else {
            modal_frame("confirm-dialog", spec, anim, now, body, close)
        };
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|d: &mut Dialogs, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    d.close(cx);
                    cx.stop_propagation();
                }
            }))
            .child(frame)
            .into_any_element()
    }
}
