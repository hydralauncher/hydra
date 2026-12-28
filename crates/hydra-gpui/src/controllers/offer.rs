//! The offer to open Big Picture when a controller connects: a small panel
//! under the title bar's Big Picture button, driven by the controller.
//!
//! It isn't modal and never takes the keyboard's focus, so typing and the
//! mouse go on as before. D-pad and stick move between its three buttons, A
//! chooses, B is Not now. It ignores the controller for a moment after it
//! opens, and leaves by itself when Hydra leaves the front, a game starts,
//! Big Picture opens or the controller disconnects (`rules::offer_stays`).

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, Bounds, BoxShadow, Context, Entity, FontWeight, Global,
    InteractiveElement, IntoElement, ParentElement, Pixels, Render, SharedString, Size,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::*, px, svg,
};
use hydra_core::big_picture::{OnControllerConnect, preference_keys::ON_CONTROLLER_CONNECT};
use hydra_gamepad::{Button, Direction, NavInput, NavInputStream};
use serde_json::{Map, json};

use super::{main_window, rules};
use crate::app::tr;
use crate::assets::icon;
use crate::components::menu_surface::{self, Align, Motion};
use crate::components::{focus, toast};
use crate::theme::{self, black, hex, white};

/// The controller does nothing for this long: the user may have been about to
/// press something.
const SHIELD: Duration = Duration::from_millis(300);
const WIDTH: f32 = 460.;
const PADDING: f32 = 24.;
const RADIUS: f32 = 10.;
/// From the title bar to the panel.
const BAR_GAP: f32 = 6.;
const BACKGROUND: u32 = 0x0d0d0d;
const TITLE: f32 = 22.;
const TITLE_ICON: f32 = 28.;
const TEXT: f32 = 18.;
const BUTTON_HEIGHT: f32 = 52.;
const HINT: f32 = 16.;
/// A controller button's circle in the hints.
const PAD_BUTTON: f32 = 26.;
const RING: f32 = 3.;
const TOAST_MS: u64 = 6_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Open,
    Later,
    Never,
}

impl Choice {
    const ALL: [Choice; 3] = [Choice::Open, Choice::Later, Choice::Never];

    fn id(self) -> &'static str {
        match self {
            Choice::Open => "controller-offer-open",
            Choice::Later => "controller-offer-later",
            Choice::Never => "controller-offer-never",
        }
    }

    fn label(self) -> SharedString {
        tr(match self {
            Choice::Open => "controller_offer.open_big_picture",
            Choice::Later => "controller_offer.not_now",
            Choice::Never => "controller_offer.dont_ask_again",
        })
    }

    /// The next choice up or down; the ends stay.
    fn moved(self, down: bool) -> Self {
        let at = Self::ALL.iter().position(|c| *c == self).unwrap_or(0);
        let next = if down { at + 1 } else { at.saturating_sub(1) };
        Self::ALL[next.min(Self::ALL.len() - 1)]
    }
}

thread_local! {
    /// The Big Picture button's bounds, from its last frame (window
    /// coordinates).
    static ANCHOR: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
}

/// The Big Picture button's place, set by the title bar while it paints.
pub fn set_anchor(bounds: Bounds<Pixels>) {
    ANCHOR.with(|a| a.set(Some(bounds)));
}

struct Shown {
    choice: Choice,
    since: Instant,
    motion: Motion,
    stream: NavInputStream,
    playstation: bool,
    /// The panel's measured size (placement needs it; the first frame hides).
    size: Rc<Cell<Option<Size<Pixels>>>>,
}

pub struct Offer {
    shown: Option<Shown>,
}

struct OfferGlobal(Entity<Offer>);

impl Global for OfferGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|_| Offer { shown: None });
    cx.set_global(OfferGlobal(entity));
}

/// The layer the shell draws at window level.
pub fn entity(cx: &App) -> Option<Entity<Offer>> {
    cx.try_global::<OfferGlobal>().map(|g| g.0.clone())
}

/// The offer shows (the Big Picture button is lit under it).
pub fn is_open(cx: &App) -> bool {
    entity(cx).is_some_and(|e| e.read(cx).open().is_some())
}

impl Offer {
    fn open(&self) -> Option<&Shown> {
        self.shown.as_ref().filter(|s| !s.motion.closing())
    }
}

pub(super) fn open(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |offer, cx| {
        let now = Instant::now();
        offer.shown = Some(Shown {
            choice: Choice::Open,
            since: now,
            motion: if theme::reduced_motion() {
                Motion::shown()
            } else {
                Motion::opening(now)
            },
            stream: NavInputStream::new(),
            playstation: super::is_playstation(),
            size: Rc::new(Cell::new(None)),
        });
        cx.notify();
    });
    super::refresh(cx);
}

fn close(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    let closed = entity.update(cx, |offer, cx| {
        if offer.open().is_none() {
            return false;
        }
        if theme::reduced_motion() {
            offer.shown = None;
        } else if let Some(shown) = offer.shown.as_mut() {
            shown.motion.close(Instant::now());
        }
        cx.notify();
        true
    });
    if closed {
        super::refresh(cx);
    }
}

/// Closes the offer when it no longer fits. Deferred: the caller may hold the
/// window or the offer.
pub fn check(cx: &mut App) {
    cx.defer(|cx| {
        if !is_open(cx) {
            return;
        }
        let main = main_window(cx);
        let controllers = super::with(|state| state.tracker.count());
        if !rules::offer_stays(super::settings(), &main, controllers) {
            close(cx);
        }
    });
}

/// The controllers changed: the offer's share of their input.
pub(super) fn pump(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    if !is_open(cx) {
        return;
    }
    // a dialog is drawn over the offer, which waits under it
    let covered = crate::shell::main_window(cx).is_some_and(|window| {
        window
            .update(cx, |_, window, cx| focus::layer_focused(window, cx))
            .unwrap_or(false)
    });
    let inputs = entity.update(cx, |offer, _| {
        let shown = offer.shown.as_mut().filter(|s| !s.motion.closing())?;
        let inputs = super::with_hub(|hub| shown.stream.pump(hub, !covered))?;
        (shown.since.elapsed() >= SHIELD).then_some(inputs)
    });
    for input in inputs.unwrap_or_default() {
        match input {
            NavInput::Direction(direction @ (Direction::Up | Direction::Down)) => {
                step(direction == Direction::Down, cx)
            }
            NavInput::Button {
                button: Button::A,
                pressed: true,
            } => {
                let chosen = entity.read(cx).open().map(|s| s.choice);
                if let Some(chosen) = chosen {
                    choose(chosen, cx);
                }
            }
            NavInput::Button {
                button: Button::B,
                pressed: true,
            } => choose(Choice::Later, cx),
            _ => {}
        }
    }
}

fn step(down: bool, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |offer, cx| {
        if let Some(shown) = offer.shown.as_mut() {
            shown.choice = shown.choice.moved(down);
            cx.notify();
        }
    });
}

fn choose(choice: Choice, cx: &mut App) {
    if !is_open(cx) {
        return;
    }
    close(cx);
    match choice {
        Choice::Open => crate::big_picture::open(cx),
        Choice::Later => {}
        Choice::Never => {
            crate::services::prefs::update(
                Map::from_iter([(
                    ON_CONTROLLER_CONNECT.to_string(),
                    json!(OnControllerConnect::Nothing.as_str()),
                )]),
                cx,
            );
            toast::show(
                toast::Kind::Success,
                tr("controller_offer.wont_ask_again"),
                Some(tr("controller_offer.change_in_settings")),
                TOAST_MS,
                cx,
            );
        }
    }
}

fn choice_button(choice: Choice, focused: bool) -> AnyElement {
    focus::keep_focus(div().id(choice.id()))
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .text_center()
        .min_h(px(BUTTON_HEIGHT))
        .px(px(16.))
        .py(px(8.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .text_size(px(TEXT))
        .line_height(px(TEXT * 1.35))
        .cursor_pointer()
        .map(|d| {
            if focused {
                d.bg(hex(theme::MUTED))
                    .border_color(hex(theme::MUTED))
                    .text_color(hex(0x000000))
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(0.), white(1.)).spread_radius(px(2. * RING)),
                        BoxShadow::new(px(0.), px(0.), hex(BACKGROUND)).spread_radius(px(RING)),
                    ])
            } else {
                d.text_color(hex(theme::MUTED)).hover(|s| s.bg(white(0.07)))
            }
        })
        .child(choice.label())
        .on_click(move |_, _, cx| choose(choice, cx))
        .into_any_element()
}

fn hint(
    playstation: bool,
    letter: &'static str,
    symbol: &'static str,
    label: SharedString,
) -> gpui::Div {
    let dark = hex(BACKGROUND);
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(PAD_BUTTON))
                .rounded_full()
                .bg(white(1.))
                .text_color(dark)
                .text_size(px(HINT * 0.85))
                .font_weight(FontWeight::BOLD)
                .child(if playstation {
                    svg()
                        .path(icon(symbol))
                        .size(px(HINT))
                        .text_color(dark)
                        .into_any_element()
                } else {
                    letter.into_any_element()
                }),
        )
        .child(label)
}

fn text(playstation: bool) -> SharedString {
    let made_for = tr("controller_offer.made_for_the_controller");
    if !super::settings().guide {
        return made_for;
    }
    let button = tr(if playstation {
        "controller_offer.or_the_ps_button"
    } else {
        "controller_offer.or_the_xbox_button"
    });
    format!("{made_for} {button}").into()
}

impl Render for Offer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.shown.as_ref().is_some_and(|s| s.motion.finished(now)) {
            self.shown = None;
        }
        let (Some(shown), Some(anchor)) = (self.shown.as_ref(), ANCHOR.with(Cell::get)) else {
            return div().into_any_element();
        };
        let closing = shown.motion.closing();
        let t = shown.motion.value(now);
        if shown.motion.running(now) {
            window.request_animation_frame();
        }
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let width = WIDTH.min(vw - 2. * menu_surface::MARGIN);
        let measured = shown.size.get();
        let height = measured.map_or(0., |s| f32::from(s.height));
        let place = menu_surface::below_trigger(anchor, width, height, Align::End, vw, vh);
        let top = place.y.max(crate::shell::TITLE_BAR_HEIGHT + BAR_GAP);
        let size_cell = shown.size.clone();
        let playstation = shown.playstation;

        let panel = div()
            .id("controller-offer")
            .absolute()
            .left(px(place.x))
            .top(px(top))
            .w(px(width))
            .p(px(PADDING))
            .flex()
            .flex_col()
            .rounded(px(RADIUS))
            .border_1()
            .border_color(theme::border())
            .bg(hex(BACKGROUND))
            .shadow(vec![
                BoxShadow::new(px(0.), px(16.), black(0.7)).blur_radius(px(48.)),
            ])
            .opacity(if measured.is_some() { t } else { 0. })
            .when(!closing, |d| d.occlude())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .text_size(px(TITLE))
                    .line_height(px(TITLE * 1.3))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(theme::MUTED))
                    .child(
                        svg()
                            .path(icon("gamepad-2"))
                            .size(px(TITLE_ICON))
                            .flex_none()
                            .text_color(hex(theme::MUTED)),
                    )
                    .child(div().min_w_0().child(tr("controller_offer.title"))),
            )
            .child(
                div()
                    .mt(px(10.))
                    .mb(px(20.))
                    .text_size(px(TEXT))
                    .line_height(px(TEXT * 1.45))
                    .text_color(hex(theme::BODY))
                    .child(text(playstation)),
            )
            .child(div().flex().flex_col().gap(px(12.)).children(
                Choice::ALL.map(|choice| choice_button(choice, !closing && choice == shown.choice)),
            ))
            .child(
                div()
                    .mt(px(20.))
                    .flex()
                    .flex_wrap()
                    .gap(px(PADDING))
                    .text_size(px(HINT))
                    .line_height(px(PAD_BUTTON))
                    .text_color(white(0.65))
                    .child(hint(
                        playstation,
                        "A",
                        "bp-ps-cross",
                        tr("controller_offer.select"),
                    ))
                    .child(hint(
                        playstation,
                        "B",
                        "bp-ps-circle",
                        tr("controller_offer.not_now"),
                    )),
            )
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
        if measured.is_none() {
            // placed once its size is known (the next frame)
            window.request_animation_frame();
            cx.notify();
        }
        div()
            .id("controller-offer-layer")
            .absolute()
            .inset_0()
            .child(panel)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::Choice;

    #[test]
    fn the_ends_of_the_offer_stay() {
        assert_eq!(Choice::Open.moved(false), Choice::Open);
        assert_eq!(Choice::Open.moved(true), Choice::Later);
        assert_eq!(Choice::Later.moved(true), Choice::Never);
        assert_eq!(Choice::Never.moved(true), Choice::Never);
        assert_eq!(Choice::Never.moved(false), Choice::Later);
    }
}
