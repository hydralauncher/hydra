//! The message list's overlays: being away from the newest message (more
//! than 200px up) with the jump-to-latest button (blooming in, the count of
//! friend messages since), the "new messages" divider, the sticky day, and
//! the list's own overlay scrollbar (4px, 6px on hover or drag, shown while
//! scrolling or hovered).

use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, StatefulInteractiveElement, Styled, Window, div, millis, prelude::*, px, svg,
};
use hydra_core::chat::{self, ChatConversation};

use super::ChatWindow;
use crate::app::tr;
use crate::assets::icon;
use crate::theme::{self, ease, hex, white};

const POP: u32 = 0x1c1c1c;

impl ChatWindow {
    /// Scrolling: entering or leaving "away" keeps where the divider goes.
    pub(super) fn update_away(&mut self, c: &ChatConversation, now: Instant) {
        if self.list.viewport_height() <= 0.0 {
            return;
        }
        let from_bottom = self.list.max() - self.list.offset(now);
        let away = from_bottom > chat::JUMP_TO_LATEST_THRESHOLD_PX as f32;
        let was_away = self.away_from.is_some();
        if away == was_away {
            return;
        }
        let latest = c.messages.last().map(|m| m.id.clone());
        let has_new = self
            .new_since
            .as_ref()
            .and_then(|id| chat::find_first_friend_message_after(&c.messages, id))
            .is_some();
        if away {
            self.away_from = latest.clone();
            // a divider still in the list keeps its place
            if !has_new {
                self.new_since = latest;
            }
            self.jump_shown = Some(Instant::now());
            self.jump_leaving = None;
        } else {
            self.away_from = None;
            // nothing arrived while away: later messages are seen live
            if !has_new {
                self.new_since = None;
            }
            self.jump_leaving = Some(Instant::now());
        }
    }

    /// The first friend message since `new_since` (where the divider goes).
    pub(super) fn first_new(&self, c: &ChatConversation) -> Option<String> {
        self.new_since
            .as_ref()
            .and_then(|id| chat::find_first_friend_message_after(&c.messages, id))
            .map(|m| m.id.clone())
    }

    /// The "new messages" divider (fresh: brighter lines, not uppercased).
    pub(super) fn new_divider(&self) -> AnyElement {
        let line = || {
            div()
                .flex_1()
                .h(px(1.))
                .bg(theme::rgba8(240, 241, 247, 0.4))
        };
        div()
            .mt(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(line())
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(tr("chat_window.new_messages")),
            )
            .child(line())
            .into_any_element()
    }

    fn jump_latest(&mut self, cx: &mut Context<Self>) {
        let max = self.list.max();
        self.list.glide_to(max, 400.0);
        self.new_since = None;
        cx.notify();
    }

    /// The last day divider scrolled out above (the sticky day's label).
    fn sticky_day(&self, c: &ChatConversation, now: Instant) -> Option<String> {
        let offset = self.list.offset(now);
        let viewport_top = self.list.viewport_top();
        let places = self.row_places.borrow();
        let days = chat::group_chat_messages(&c.messages, None);
        days.iter()
            .rev()
            .find(|d| {
                places.get(&format!("day:{}", d.key)).is_some_and(|p| {
                    let content_top = p.top - viewport_top + p.offset;
                    content_top + p.height <= offset
                })
            })
            .map(|d| super::view::day_label(d.date))
    }

    /// The sticky day, the jump button and the scrollbar over the list.
    pub(super) fn render_list_overlays(
        &mut self,
        c: &ChatConversation,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut layers = Vec::new();
        let away = self.away_from.is_some();
        // the sticky day (fades in over 150ms)
        if away && let Some(label) = self.sticky_day(c, now) {
            let shown = *self.sticky_shown.get_or_insert(now);
            let t = (shown.elapsed().as_secs_f32() / 0.15).min(1.0);
            if t < 1.0 {
                window.request_animation_frame();
            }
            layers.push(
                div()
                    .absolute()
                    .top(px(8.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .opacity(theme::ease(t))
                            .px(px(9.))
                            .py(px(5.))
                            .rounded(px(6.))
                            .bg(theme::rgba8(28, 28, 28, 0.92))
                            .border_1()
                            .border_color(theme::border())
                            .shadow(vec![
                                gpui::BoxShadow::new(px(0.), px(4.), theme::black(0.4))
                                    .blur_radius(px(12.)),
                            ])
                            .text_size(px(theme::TINY_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::SUBTLE))
                            .child(label.to_uppercase()),
                    )
                    .into_any_element(),
            );
        } else {
            self.sticky_shown = None;
        }
        // the jump button: in over 260ms (opacity, scale(.6), blur(8px) to
        // none), out over 160ms ease-in (to opacity 0, scale(.8), blur(4px))
        let leaving = self
            .jump_leaving
            .filter(|at| at.elapsed().as_millis() < 160);
        if away || leaving.is_some() {
            let (opacity, scale, blur) = match leaving {
                Some(at) => {
                    let t = theme::ease_in((at.elapsed().as_secs_f32() / 0.16).min(1.0));
                    (1.0 - t, 1.0 - 0.2 * t, 4.0 * t)
                }
                None => {
                    let at = self.jump_shown.unwrap_or(now);
                    let t = theme::cubic_bezier(
                        0.2,
                        0.8,
                        0.2,
                        1.0,
                        (at.elapsed().as_secs_f32() / 0.26).min(1.0),
                    );
                    (t, 0.6 + 0.4 * t, 8.0 * (1.0 - t))
                }
            };
            if opacity < 1.0 || leaving.is_some() {
                window.request_animation_frame();
            }
            let count = self
                .away_from
                .as_ref()
                .map(|id| chat::count_friend_messages_after(&c.messages, id))
                .unwrap_or(0);
            if count == 0 {
                self.badge_shown = None;
            }
            let badge = (count > 0).then(|| {
                let at = *self.badge_shown.get_or_insert(now);
                // the badge pops in: 0.26s, 0.12s in
                let ms = at.elapsed().as_secs_f32() * 1000.0 - 120.0;
                let (fade, s) = super::keyframes::badge_in(ms / 260.0);
                if ms < 260.0 {
                    window.request_animation_frame();
                }
                div()
                    .absolute()
                    .top(px(-6.))
                    .right(px(-6.))
                    .opacity(fade)
                    .when(s != 1.0, |d| d.transform(gpui::ElementTransform::scale(s)))
                    .h(px(22.))
                    .min_w(px(22.))
                    .px(px(4.))
                    .rounded_full()
                    .bg(hex(theme::MUTED))
                    .border_2()
                    .border_color(hex(theme::BACKGROUND))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(theme::TINY_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::BACKGROUND))
                    .child(if count > 99 {
                        "99+".to_string()
                    } else {
                        count.to_string()
                    })
            });
            layers.push(
                div()
                    .absolute()
                    .right(px(16.))
                    .bottom(px(12.))
                    .size(px(36.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .id("chat-jump")
                            .relative()
                            .size(px(36.))
                            .opacity(opacity)
                            .when(scale != 1.0, |d| {
                                d.transform(gpui::ElementTransform::scale(scale))
                            })
                            .when(blur > 0.01, |d| d.blur(px(blur)))
                            .rounded_full()
                            .bg(hex(POP))
                            .border_1()
                            .border_color(white(0.12))
                            .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                            .hover(|s| s.border_color(white(0.3)))
                            .shadow(vec![
                                gpui::BoxShadow::new(px(0.), px(6.), theme::black(0.5))
                                    .blur_radius(px(16.)),
                            ])
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_click(cx.listener(|w, _, _, cx| w.jump_latest(cx)))
                            .child(
                                svg()
                                    .path(icon("arrow-down-16"))
                                    .size(px(16.))
                                    .text_color(hex(theme::MUTED)),
                            )
                            .children(badge),
                    )
                    .into_any_element(),
            );
        }
        // the scrollbar: the overlay thumb
        let max = self.list.max();
        let viewport_h = self.list.viewport_height();
        if max >= 1.0 && viewport_h > 0.0 {
            let content_h = self.list.content_height();
            let track = viewport_h - 8.0;
            let thumb_h = track.min((viewport_h / content_h * track).max(24.0));
            let progress = (self.list.offset(now) / max).clamp(0.0, 1.0);
            let scrolling = self
                .list_scrolled_at
                .is_some_and(|at| at.elapsed().as_millis() < 1000)
                || self.list.animating(now);
            if scrolling {
                window.request_animation_frame();
            }
            let dragging = self.thumb_drag.is_some();
            let shown = scrolling || dragging || self.list_hovered;
            let wide = dragging || self.thumb_hovered;
            layers.push(
                div()
                    .id("chat-scrollbar")
                    .absolute()
                    .top(px(4.))
                    .right(px(3.))
                    .w(px(6.))
                    .h(px(track))
                    .opacity(if shown { 1.0 } else { 0.0 })
                    .transitions(|t| t.opacity(millis(200).with_easing(ease)))
                    .child(
                        div()
                            .id("chat-scrollbar-thumb")
                            .absolute()
                            .right_0()
                            .top(px(progress * (track - thumb_h)))
                            .w(px(if wide { 6. } else { 4. }))
                            .h(px(thumb_h))
                            .rounded(px(3.))
                            .bg(if wide { white(0.36) } else { white(0.22) })
                            .transitions(|t| t.bg(millis(150).with_easing(ease)))
                            .on_hover(cx.listener(|w, hovered: &bool, _, cx| {
                                w.thumb_hovered = *hovered;
                                cx.notify();
                            }))
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(move |w, ev: &gpui::MouseDownEvent, _, cx| {
                                    let offset = w.list.offset(Instant::now());
                                    w.thumb_drag =
                                        Some((f32::from(ev.position.y), offset, track - thumb_h));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .into_any_element(),
            );
        }
        layers
    }

    /// The thumb's drag (from the root, so it follows the pointer anywhere).
    pub(super) fn thumb_drag_to(&mut self, y: f32, cx: &mut Context<Self>) {
        let Some((start_y, start_offset, room)) = self.thumb_drag else {
            return;
        };
        if room <= 0.0 {
            return;
        }
        let max = self.list.max();
        self.list
            .scroll_to(start_offset + (y - start_y) * max / room);
        self.stick_bottom = false;
        cx.notify();
    }
}
