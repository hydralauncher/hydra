//! The game page's randomizer: on a page opened with `fromRandomizer`, the
//! floating "Next suggestion" button that opens the next game of the
//! shuffled Steam250 list.
//!
//! The button slides in once and its 1s lock outlives the navigation, yet
//! each game gets a page of its own: the shell hands the old page's button
//! to the new one (`take_randomizer` / `enable_randomizer`).
//!
//! Every game page asks for the next random game once
//! (`load_random_game`), with or without the button, so the shared list
//! moves on.

use std::time::{Duration, Instant};

use crate::app::tr;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MotionDurationExt, ParentElement,
    StatefulInteractiveElement, Styled, div, img, millis, prelude::*, px,
};

use super::GamePage;
use crate::nav::{NavEvent, encode};
use crate::theme::{self, Tween, ease, hex, rgba8, white};

/// After a click, the button stays disabled this long.
const LOCK: Duration = Duration::from_millis(1000);

pub struct Randomizer {
    /// The next random game for this page (objectId, title); `None` while
    /// it loads or when the list is empty.
    next: Option<(String, String)>,
    /// The slide-in: 0.3s cubic-bezier(0.33, 1, 0.68, 1)
    slide: Tween,
    locked_until: Option<Instant>,
}

impl GamePage {
    /// The next game of the shared list for this page, for the button when
    /// it shows.
    pub fn load_random_game(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        crate::pages::home::next_random_game(move |game, cx| {
            let _ = weak.update(cx, |page, cx| {
                if let Some(r) = page.randomizer.as_mut() {
                    r.next = game;
                    cx.notify();
                }
            });
        });
    }

    /// The page was opened with `fromRandomizer`: the button (the previous
    /// page's when it had one); `load_random_game` fills it in.
    pub fn enable_randomizer(&mut self, carried: Option<Randomizer>, cx: &mut Context<Self>) {
        let mut randomizer = carried.unwrap_or_else(|| {
            let mut slide =
                Tween::new(0.0, 300.0, |t| theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, t));
            slide.set(1.0, Instant::now());
            Randomizer {
                next: None,
                slide,
                locked_until: None,
            }
        });
        // a new game: the next one is asked again
        randomizer.next = None;
        // the click's lock ends on this page
        if let Some(at) = randomizer.locked_until {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(at.saturating_duration_since(Instant::now()))
                    .await;
                let _ = this.update(cx, |_: &mut GamePage, cx| cx.notify());
            })
            .detach();
        }
        self.randomizer = Some(randomizer);
    }

    /// The button, for the next page of the same route.
    pub fn take_randomizer(&mut self) -> Option<Randomizer> {
        self.randomizer.take()
    }

    fn on_randomizer_click(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.randomizer.as_mut() else {
            return;
        };
        let Some((object_id, title)) = r.next.clone() else {
            return;
        };
        r.locked_until = Some(Instant::now() + LOCK);
        cx.emit(NavEvent::Navigate(format!(
            "/game/steam/{object_id}?title={}&fromRandomizer=1",
            encode(&title)
        )));
    }

    pub(super) fn render_randomizer(
        &mut self,
        now: Instant,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let r = self.randomizer.as_mut()?;
        if r.locked_until.is_some_and(|at| now >= at) {
            r.locked_until = None;
        }
        let locked = r.locked_until.is_some();
        let disabled = r.next.is_none() || locked;
        let t = r.slide.value(now);
        let sliding = r.slide.running(now);
        if sliding {
            window.request_animation_frame();
        }
        let stars = crate::gifs::get("stars-animated", 70.);
        let button =
            div()
                .id("game-randomizer")
                .min_h(px(40.))
                .px(px(16.))
                .py(px(12.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .text_size(px(theme::BUTTON_SIZE))
                .text_color(hex(theme::MUTED))
                // disabled, the outline button has no background
                .bg(if disabled { white(0.0) } else { white(0.08) })
                .backdrop_blur(px(20.))
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(0.), rgba8(0, 0, 0, 0.8)).blur_radius(px(10.)),
                    gpui::BoxShadow::new(px(0.), px(2.), white(0.1)).blur_radius(px(8.)),
                ])
                // the slide-in's opacity wins over the disabled one
                .opacity(if !sliding && disabled {
                    theme::DISABLED_OPACITY
                } else {
                    1.0
                })
                .transitions(|t| {
                    crate::custom_theme::apply::eased(
                        t.bg(millis(200).with_easing(ease))
                            .text_color(millis(200).with_easing(ease))
                            .opacity(millis(200).with_easing(ease)),
                        crate::custom_theme::slot::RANDOMIZER_BUTTON,
                    )
                })
                // button.button--outline.game-details__randomizer-button
                .map(|d| {
                    let slot = crate::custom_theme::slot::RANDOMIZER_BUTTON;
                    crate::custom_theme::apply::boxed(
                        crate::custom_theme::apply::text(
                            crate::custom_theme::apply::surface(d, slot, 8.),
                            slot,
                        ),
                        slot,
                        crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
                    )
                })
                .hover(|s| {
                    crate::custom_theme::apply::hover(
                        s.bg(white(0.12)).text_color(hex(theme::BODY)),
                        crate::custom_theme::slot::RANDOMIZER_BUTTON,
                    )
                })
                .map(|d| {
                    if disabled {
                        d.cursor(gpui::CursorStyle::OperationNotAllowed)
                    } else {
                        d.cursor_pointer()
                            .active(|s| s.opacity(theme::ACTIVE_OPACITY))
                            .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                page.on_randomizer_click(cx)
                            }))
                    }
                })
                // the stars: the 70px gif around a 16px box
                .child(div().relative().size(px(16.)).flex_none().children(
                    stars.map(|s| img(s).absolute().left(px(-27.)).top(px(-28.)).size(px(70.))),
                ))
                .child(
                    div()
                        .whitespace_nowrap()
                        .child(tr("game_details.next_suggestion")),
                );
        // fixed 40px from the bottom and 16px from the right, over the page,
        // sliding up from 56px lower
        Some(
            div()
                .absolute()
                .right(px(16.))
                .bottom(px(40. - 56. * (1. - t)))
                .opacity(t)
                .child(button)
                .into_any_element(),
        )
    }
}
