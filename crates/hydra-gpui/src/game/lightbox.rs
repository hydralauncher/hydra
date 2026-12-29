//! The gallery viewer: an rgba(0,0,0,.9) backdrop (#000 in fullscreen)
//! fading in over 0.2s and going at once; the stage easing in from 0.96
//! (0.32s, not in fullscreen); two layers crossfading 0.28s between items;
//! the top bar (counter, title, close), the nav buttons and the filmstrip,
//! all fading out when idle in fullscreen (0.5s, 2.5s otherwise for a
//! trailer); the fullscreen corner buttons; a click on the backdrop closes
//! it outside fullscreen.

use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, Corners, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    linear_color_stop, linear_gradient, millis, point, prelude::*, px, size, svg,
};

use super::GamePage;
use crate::assets::icon;
use crate::components::tooltip::{self, Place};
use crate::theme::{self, Tween, black, ease, hex, white};

const FILM_THUMB_W: f32 = 64.0 * 16.0 / 9.0;

fn ease_out_quint(t: f32) -> f32 {
    theme::cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

fn leaving(t: f32) -> f32 {
    theme::cubic_bezier(0.55, 0.0, 1.0, 0.45, t)
}

pub struct Lightbox {
    pub index: usize,
    /// the backdrop's fade in (0.2s ease-out); it closes at once
    pub open: Tween,
    /// the stage's entrance: 0.96 -> 1 and the fade (0.32s, not in fullscreen)
    pub media_in: Tween,
    /// fullscreen: #000, no padding, idle chrome after 0.5s
    pub fullscreen: bool,
    /// opened straight into fullscreen: leaving fullscreen closes it
    pub close_on_fullscreen_exit: bool,
    /// the two crossfade layers' items and which one is on top
    pub slots: [usize; 2],
    pub a_on_top: bool,
    /// each layer's opacity and its target (0.28s; the top one eases out,
    /// the one leaving eases in)
    layer_fade: [Tween; 2],
    layer_target: [f32; 2],
    /// the chrome's auto-hide
    idle: bool,
    idle_at: Option<Instant>,
    alarm: crate::pace::Alarm,
    chrome: Tween,
    /// The pointer over the chrome: the top bar, the filmstrip, a trailer's
    /// controls bar.
    over_chrome: [bool; 3],
    /// the nav and close buttons' hidden state: opacity (0.3s) and the 0.6
    /// scale (0.2s ease-out-quint)
    buttons: [(Tween, Tween); 3],
    /// the filmstrip's offset, its last width and the hovered thumb's lift
    film_scroll: crate::scroll::SmoothScroll,
    film_width: f32,
    film_max: f32,
    film_hover: Option<usize>,
    film_lift: Vec<Tween>,
}

impl Lightbox {
    pub fn new(index: usize, fullscreen: bool, video: bool, ready: bool, now: Instant) -> Self {
        let mut open = Tween::new(0.0, 200.0, theme::ease_out);
        open.set(1.0, now);
        let mut media_in = Tween::new(0.0, 320.0, ease_out_quint);
        if fullscreen {
            media_in.jump(1.0);
        } else {
            media_in.set(1.0, now);
        }
        let top = if ready { 1.0 } else { 0.0 };
        let mut lb = Lightbox {
            index,
            open,
            media_in,
            fullscreen,
            close_on_fullscreen_exit: fullscreen,
            slots: [index, index],
            a_on_top: true,
            layer_fade: [
                Tween::new(top, 280.0, theme::ease_out),
                Tween::new(0.0, 280.0, leaving),
            ],
            layer_target: [top, 0.0],
            idle: fullscreen && !video,
            idle_at: None,
            alarm: Default::default(),
            chrome: Tween::new(if fullscreen && !video { 0.0 } else { 1.0 }, 300.0, ease),
            over_chrome: [false; 3],
            buttons: std::array::from_fn(|_| {
                (
                    Tween::new(1.0, 300.0, ease),
                    Tween::new(1.0, 200.0, ease_out_quint),
                )
            }),
            film_scroll: Default::default(),
            film_width: 0.0,
            film_max: 0.0,
            film_hover: None,
            film_lift: Vec::new(),
        };
        if !fullscreen {
            lb.wake(now);
        }
        lb
    }

    /// Activity: the chrome comes back and the idle timer starts again
    /// (not while the pointer is over the top bar or the filmstrip).
    pub fn wake(&mut self, now: Instant) {
        self.idle = false;
        self.idle_at = (!self.over_chrome.iter().any(|o| *o)).then(|| {
            now + std::time::Duration::from_millis(if self.fullscreen { 500 } else { 2500 })
        });
    }

    /// The pointer entered or left one of the chrome's parts (then the
    /// activity wakes the chrome).
    pub(super) fn set_over_chrome(&mut self, part: usize, over: bool, now: Instant) {
        if let Some(slot) = self.over_chrome.get_mut(part) {
            *slot = over;
        }
        self.wake(now);
    }

    fn running(&self, now: Instant) -> bool {
        self.open.running(now)
            || self.media_in.running(now)
            || self.layer_fade.iter().any(|t| t.running(now))
            || self.chrome.running(now)
            || self
                .buttons
                .iter()
                .any(|(a, b)| a.running(now) || b.running(now))
            || self.film_lift.iter().any(|t| t.running(now))
            || self.film_scroll.animating(now)
    }

    /// Scrolls the filmstrip's thumb `i` into view, at once.
    fn scroll_film_to(&mut self, i: usize, count: usize) {
        let content = count as f32 * (FILM_THUMB_W + 8.0);
        let max = (content - self.film_width).max(0.0);
        let left = 4.0 + i as f32 * (FILM_THUMB_W + 8.0);
        let shown = self.film_scroll.target();
        if left < shown || left + FILM_THUMB_W > shown + self.film_width {
            self.film_scroll
                .set((left + FILM_THUMB_W / 2.0 - self.film_width / 2.0).clamp(0.0, max));
        }
    }
}

impl GamePage {
    /// navigate(i): the other layer takes the item and comes on top.
    pub(super) fn lightbox_navigate(&mut self, i: usize) {
        let count = self.media.len();
        let Some(lb) = self.lightbox.as_mut() else {
            return;
        };
        if i >= count || i == lb.index {
            return;
        }
        lb.index = i;
        if lb.a_on_top {
            lb.slots[1] = i;
        } else {
            lb.slots[0] = i;
        }
        lb.a_on_top = !lb.a_on_top;
        lb.scroll_film_to(i, count);
        self.update_media_window();
        self.sync_video();
    }

    pub(super) fn lightbox_close(&mut self) {
        self.lightbox = None;
        // the viewer's controls bar went with it
        self.chrome.over_controls = false;
        self.update_media_window();
        self.sync_video();
    }

    /// Toggles fullscreen: leaving a viewer opened in fullscreen closes it;
    /// entering it on an image hides the chrome at once.
    pub(super) fn lightbox_toggle_fullscreen(&mut self, now: Instant) {
        let video = self
            .lightbox
            .as_ref()
            .and_then(|lb| self.media.get(lb.index))
            .is_some_and(|m| m.is_video);
        let Some(lb) = self.lightbox.as_mut() else {
            return;
        };
        if lb.fullscreen && lb.close_on_fullscreen_exit {
            self.lightbox_close();
            return;
        }
        lb.fullscreen = !lb.fullscreen;
        // the controls bar moves (and grows) under the pointer
        lb.over_chrome[2] = false;
        self.chrome.over_controls = false;
        if lb.fullscreen && !video {
            lb.idle = true;
            lb.idle_at = None;
        } else {
            lb.wake(now);
        }
        self.chrome.wake();
    }

    /// The viewer's keys. True when handled.
    pub(super) fn lightbox_key(&mut self, key: &str, shift: bool, now: Instant) -> bool {
        let Some(lb) = self.lightbox.as_ref() else {
            return false;
        };
        let (index, count, fullscreen, close_on_exit) = (
            lb.index,
            self.media.len(),
            lb.fullscreen,
            lb.close_on_fullscreen_exit,
        );
        let video = self.media.get(index).is_some_and(|m| m.is_video)
            && self.player.as_ref().is_some_and(|p| p.index == index);
        // W A S D act as the arrows
        let key = super::player_ui::resolve_media_key(key);
        match key {
            // Escape: an open quality menu closes first
            "escape" if super::player_ui::dismiss_menu(self) => return true,
            "escape" => {
                if fullscreen && !close_on_exit {
                    self.lightbox_toggle_fullscreen(now);
                } else {
                    self.lightbox_close();
                }
                return true;
            }
            "f" => {
                self.lightbox_toggle_fullscreen(now);
                return true;
            }
            _ => {}
        }
        // a trailer: Space/K, M, the volume and 5s seeks (Shift+arrow navigates)
        let media_key = matches!(key, "space" | "k" | "m" | "up" | "down" | "home" | "end")
            || (matches!(key, "left" | "right") && !shift);
        if video && media_key && super::player_ui::on_key(self, key, shift) {
            if let Some(lb) = self.lightbox.as_mut() {
                lb.wake(now);
            }
            return true;
        }
        match key {
            "left" | "pageup" => self.lightbox_navigate(index.saturating_sub(1)),
            "right" | "pagedown" => self.lightbox_navigate(index + 1),
            "home" => self.lightbox_navigate(0),
            "end" => self.lightbox_navigate(count.saturating_sub(1)),
            _ => return false,
        }
        true
    }

    /// The viewer's layer (None while closed).
    pub(super) fn render_lightbox(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let count = self.media.len();
        let hold = self
            .player
            .as_ref()
            .is_some_and(|p| super::player_ui::viewer_holds(&self.chrome, p));
        // which layers have their full image (a trailer: its poster)
        let ready = |page: &GamePage, i: usize| page.images.get(&format!("full:{i}")).is_some();
        let (ready_a, ready_b) = {
            let lb = self.lightbox.as_ref()?;
            (ready(self, lb.slots[0]), ready(self, lb.slots[1]))
        };
        let lb = self.lightbox.as_mut()?;
        let index = lb.index;
        let fullscreen = lb.fullscreen;
        let is_video = self.media.get(index).is_some_and(|m| m.is_video);
        // ---- the idle timer and the chrome
        if lb.idle_at.is_some_and(|at| now >= at) {
            lb.idle = true;
            lb.idle_at = None;
        }
        let chrome_hidden = lb.idle && !(if is_video { hold } else { !fullscreen });
        let want = if chrome_hidden { 0.0 } else { 1.0 };
        if lb.chrome.target() != want {
            lb.chrome.set(want, now);
        }
        let chrome_t = lb.chrome.value(now);
        // ---- the layers' crossfade
        for k in 0..2 {
            let on_top = (k == 0) == lb.a_on_top;
            let other_ready = if k == 0 { ready_b } else { ready_a };
            let mine = if k == 0 { ready_a } else { ready_b };
            let target = if on_top {
                if mine { 1.0 } else { 0.0 }
            } else if other_ready {
                0.0
            } else {
                1.0
            };
            if lb.layer_target[k] != target {
                let from = lb.layer_fade[k].value(now);
                lb.layer_fade[k] =
                    Tween::new(from, 280.0, if on_top { theme::ease_out } else { leaving });
                lb.layer_fade[k].set(target, now);
                lb.layer_target[k] = target;
            }
        }
        // ---- the buttons: close, previous, next
        let hidden = [
            false,
            index == 0 || chrome_hidden,
            index + 1 >= count || chrome_hidden,
        ];
        for (k, h) in hidden.iter().enumerate() {
            let want = if *h { 0.0 } else { 1.0 };
            if lb.buttons[k].0.target() != want {
                lb.buttons[k].0.set(want, now);
                lb.buttons[k].1.set(want, now);
            }
        }
        if lb.film_lift.len() != count {
            lb.film_lift = (0..count)
                .map(|_| Tween::new(0.0, 200.0, ease_out_quint))
                .collect();
        }
        for (i, t) in lb.film_lift.iter_mut().enumerate() {
            let want = if lb.film_hover == Some(i) && i != index {
                1.0
            } else {
                0.0
            };
            if t.target() != want {
                t.set(want, now);
            }
        }
        lb.alarm.set(lb.idle_at, now, cx);
        if lb.running(now) {
            self.needs_frame = true;
        }
        let lb = self.lightbox.as_ref()?;
        let open_t = lb.open.value(now);
        let stage_t = lb.media_in.value(now);
        let show_filmstrip = count > 1 && !(fullscreen && is_video);
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let (pad_top, pad_side, pad_bottom) = if fullscreen {
            (0.0, 0.0, 0.0)
        } else {
            (64.0, 88.0, if show_filmstrip { 104.0 } else { 24.0 })
        };
        let box_w = vw - 2.0 * pad_side;
        let box_h = vh - pad_top - pad_bottom;
        let stage_scale = 0.96 + 0.04 * stage_t;

        // ---- the two layers
        let mut layers: Vec<AnyElement> = Vec::new();
        let order = if lb.a_on_top { [1, 0] } else { [0, 1] };
        let mut top_frame = None;
        for k in order {
            let slot = lb.slots[k];
            let Some(item) = self.media.get(slot) else {
                continue;
            };
            let alpha = lb.layer_fade[k].value(now).clamp(0.0, 1.0);
            let on_top = (k == 0) == lb.a_on_top;
            let image = self
                .images
                .get(&format!("full:{slot}"))
                .or_else(|| self.images.get(&format!("thumb:{slot}")))
                .cloned();
            let aspect = image.as_ref().map_or(16.0 / 9.0, |i| i.aspect()).max(0.01);
            let fw = box_w.min(box_h * aspect);
            let fh = fw / aspect;
            // the stage's entrance scales the frame around the window's center
            let (cx0, cy0) = (vw / 2.0, vh / 2.0);
            let fx = pad_side + (box_w - fw) / 2.0;
            let fy = pad_top + (box_h - fh) / 2.0;
            let frame = Bounds {
                origin: point(
                    px(cx0 + (fx - cx0) * stage_scale),
                    px(cy0 + (fy - cy0) * stage_scale),
                ),
                size: size(px(fw * stage_scale), px(fh * stage_scale)),
            };
            if on_top {
                top_frame = Some((frame, item.is_video));
            }
            let frame_video = self
                .player
                .as_ref()
                .filter(|p| p.index == slot && item.is_video)
                .and_then(|p| p.frame.clone());
            let fit = self
                .player
                .as_ref()
                .map(|p| p.fit.clone())
                .unwrap_or_default();
            let seen = self
                .player
                .as_ref()
                .filter(|p| p.index == slot && item.is_video)
                .map(|p| p.seen.clone());
            if alpha <= 0.001 {
                continue;
            }
            let radius = if fullscreen { 0.0 } else { 8.0 };
            let layer = canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    if let Some(seen) = &seen {
                        super::media::mark_seen(window, frame, seen);
                    }
                    let radii = Corners::all(px(radius));
                    if !fullscreen {
                        window.paint_drop_shadows(
                            frame,
                            radii,
                            0.0,
                            &[gpui::BoxShadow::new(px(0.), px(16.), black(0.6))
                                .blur_radius(px(48.))],
                        );
                    }
                    let paint = |window: &mut Window| {
                        if let Some(video) = frame_video {
                            let s = video.size();
                            let rect = contain(frame, s.width.0 as f32 / s.height.0.max(1) as f32);
                            super::media::paint_frame(window, rect, rect, radii, video, &fit);
                        } else if let Some(image) = image {
                            let rect = contain(frame, image.aspect());
                            let _ = window.paint_image(
                                rect,
                                rect,
                                radii,
                                0.0,
                                image.image.still(),
                                0,
                                false,
                            );
                        }
                    };
                    paint(window);
                },
            )
            .absolute()
            .inset_0();
            // the crossfade is a real opacity (an offscreen pass only while it
            // runs): a black veil over the leaving image would read as a
            // fade through black
            layers.push(
                div()
                    .absolute()
                    .inset_0()
                    .when(alpha < 0.999, |d| d.opacity(alpha))
                    .child(layer)
                    .into_any_element(),
            );
        }
        // the frame swallows the backdrop's click; a trailer toggles on a
        // click and fullscreen on a double click
        let frame_el = top_frame.map(|(frame, video)| {
            let el = div()
                .id("lightbox-frame")
                .absolute()
                .left(frame.origin.x)
                .top(frame.origin.y)
                .w(frame.size.width)
                .h(frame.size.height)
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this: &mut GamePage, _, _, cx| {
                        this.activating_press = this.press_activates_trailer();
                        cx.stop_propagation();
                    }),
                )
                .on_click(
                    cx.listener(move |this: &mut GamePage, ev: &gpui::ClickEvent, _, cx| {
                        // (the press that brought the window back already
                        // resumed the trailer: toggling would pause it again)
                        let activating = std::mem::take(&mut this.activating_press);
                        if !video {
                            return;
                        }
                        if ev.click_count() == 2 {
                            this.lightbox_toggle_fullscreen(Instant::now());
                        } else if this.chrome.quality_open {
                            this.chrome.quality_open = false;
                        } else if let Some(p) = this.player.as_mut() {
                            if activating {
                                p.play();
                            } else if p.playing && !p.ended {
                                p.pause();
                            } else {
                                p.play();
                            }
                        }
                        cx.notify();
                    }),
                );
            // the trailer's controls over the frame (the viewer variant, or
            // fullscreen); a 40px corner button on an image outside fullscreen
            let chrome = if video && self.player.as_ref().is_some_and(|p| p.index == index) {
                let variant = if fullscreen {
                    super::player_ui::Variant::Fullscreen
                } else {
                    super::player_ui::Variant::Viewer
                };
                super::player_ui::render(self, variant, !chrome_hidden, None, now, cx)
            } else if !fullscreen {
                Some(
                    tooltip::attach(
                        corner_button("lightbox-corner", "corners-out", 40.0, 24.0).on_click(
                            cx.listener(|this: &mut GamePage, _, _, cx| {
                                this.lightbox_toggle_fullscreen(Instant::now());
                                cx.notify();
                            }),
                        ),
                        "lightbox-corner",
                        format!("{} (F)", crate::app::tr("game_details.fullscreen")),
                        Place::Top,
                    )
                    .absolute()
                    .right(px(16.))
                    .bottom(px(8.))
                    .into_any_element(),
                )
            } else {
                None
            };
            el.children(chrome).into_any_element()
        });

        // ---- the top bar
        let title: SharedString = self
            .media
            .get(index)
            .map(|m| m.title.clone())
            .unwrap_or_default();
        let (close_a, close_s) = {
            let lb = self.lightbox.as_ref()?;
            (lb.buttons[0].0.value(now), lb.buttons[0].1.value(now))
        };
        let top_bar = div()
            .id("lightbox-top")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(64.))
            .when(fullscreen, |d| {
                d.bg(linear_gradient(
                    180.,
                    linear_color_stop(black(0.7), 0.),
                    linear_color_stop(black(0.0), 1.),
                ))
            })
            .when(chrome_t < 0.999, |d| d.opacity(chrome_t))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_hover(cx.listener(|this: &mut GamePage, h: &bool, _, cx| {
                if let Some(lb) = this.lightbox.as_mut() {
                    lb.over_chrome[0] = *h;
                    lb.wake(Instant::now());
                }
                cx.notify();
            }))
            .pl(px(24.))
            .pr(px(16.))
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(white(0.5))
                            .child(format!("{} / {}", index + 1, count)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(title),
                    ),
            )
            .when(!fullscreen, |d| {
                d.child(tooltip::attach(
                    circle_button(
                        "lightbox-close",
                        "x",
                        40.0,
                        20.0,
                        black(0.5),
                        close_a,
                        close_s,
                    )
                    .on_click(cx.listener(|this: &mut GamePage, _, _, cx| {
                        this.lightbox_close();
                        cx.notify();
                    })),
                    "lightbox-close",
                    format!("{} (Esc)", crate::app::tr("game_details.close")),
                    Place::Bottom,
                ))
            });

        // ---- the nav buttons
        let rest = if fullscreen { black(0.35) } else { black(0.5) };
        let nav = |id: &'static str, glyph: &'static str, k: usize, page: &GamePage| {
            let lb = page.lightbox.as_ref()?;
            let (a, s) = (lb.buttons[k].0.value(now), lb.buttons[k].1.value(now));
            (a > 0.001).then(|| circle_button(id, glyph, 48.0, 28.0, rest, a, s))
        };
        let prev = nav("lightbox-prev", "chevron-left", 1, self).map(|b| {
            b.absolute()
                .left(px(16.))
                .top(px(vh / 2.0 - 24.0))
                .on_click(cx.listener(move |this: &mut GamePage, _, _, cx| {
                    this.lightbox_navigate(index.saturating_sub(1));
                    cx.notify();
                }))
        });
        let next = nav("lightbox-next", "chevron-right", 2, self).map(|b| {
            b.absolute()
                .right(px(16.))
                .top(px(vh / 2.0 - 24.0))
                .on_click(cx.listener(move |this: &mut GamePage, _, _, cx| {
                    this.lightbox_navigate(index + 1);
                    cx.notify();
                }))
        });

        // ---- the filmstrip
        let film = show_filmstrip.then(|| self.render_filmstrip(vw, index, chrome_t, now, cx));

        let lb = self.lightbox.as_ref()?;
        let layer = div()
            .id("lightbox")
            .absolute()
            .inset_0()
            .map(crate::overlay::block_presses)
            .bg(if fullscreen { black(1.0) } else { black(0.9) })
            .when(open_t < 0.999, |d| d.opacity(open_t))
            // the page underneath doesn't scroll
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .on_mouse_move(
                cx.listener(|this: &mut GamePage, _: &gpui::MouseMoveEvent, _, cx| {
                    if let Some(lb) = this.lightbox.as_mut() {
                        lb.wake(Instant::now());
                    }
                    this.chrome.wake();
                    cx.notify();
                }),
            )
            // any press shows the chrome again, caught before the children
            // can stop it
            .capture_any_mouse_down(cx.listener(
                |this: &mut GamePage, _: &gpui::MouseDownEvent, _, cx| {
                    if let Some(lb) = this.lightbox.as_mut() {
                        lb.wake(Instant::now());
                    }
                    cx.notify();
                },
            ))
            .on_click(cx.listener(|this: &mut GamePage, _, _, cx| {
                if this.lightbox.as_ref().is_some_and(|lb| !lb.fullscreen) {
                    this.lightbox_close();
                    cx.notify();
                }
            }))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .when(stage_t < 0.999, |d| d.opacity(stage_t))
                    .children(layers)
                    .children(frame_el),
            )
            .child(top_bar)
            .children(prev)
            .children(next)
            .children(film);
        let _ = lb;
        Some(layer.into_any_element())
    }

    fn render_filmstrip(
        &mut self,
        vw: f32,
        index: usize,
        chrome_t: f32,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = self.media.len();
        let Some(lb) = self.lightbox.as_mut() else {
            return div().into_any_element();
        };
        let fullscreen = lb.fullscreen;
        let film_w = vw - 48.0 - if fullscreen { 72.0 } else { 0.0 };
        lb.film_width = film_w;
        let content = count as f32 * (FILM_THUMB_W + 8.0);
        let max = (content - film_w).max(0.0);
        lb.film_max = max;
        lb.film_scroll.clamp(max);
        // a strip narrower than its box is centered
        let offset = ((film_w - content) / 2.0).max(0.0) - lb.film_scroll.offset(now);
        let hover = lb.film_hover;
        let lifts: Vec<f32> = lb.film_lift.iter().map(|t| t.value(now)).collect();
        let mut thumbs = Vec::new();
        for i in 0..count {
            let active = i == index;
            let hovered = hover == Some(i);
            let opacity = if active {
                1.0
            } else if hovered {
                if fullscreen { 1.0 } else { 0.85 }
            } else if fullscreen {
                0.8
            } else {
                0.4
            };
            let border = if active {
                hex(theme::MUTED)
            } else if fullscreen {
                white(if hovered { 0.6 } else { 0.25 })
            } else {
                white(0.0)
            };
            let image = self.images.get(&format!("thumb:{i}")).cloned();
            let video = self.media[i].is_video;
            let lift = lifts.get(i).copied().unwrap_or(0.0);
            thumbs.push(
                div()
                    .id(("film-thumb", i))
                    .absolute()
                    .left(px(offset + 4.0 + i as f32 * (FILM_THUMB_W + 8.0)))
                    .top(px(4.0 - 2.0 * lift))
                    .w(px(FILM_THUMB_W))
                    .h(px(64.))
                    .rounded(px(6.))
                    .overflow_hidden()
                    .bg(hex(theme::DARK_BACKGROUND))
                    .cursor_pointer()
                    .on_hover(cx.listener(move |this: &mut GamePage, h: &bool, _, cx| {
                        if let Some(lb) = this.lightbox.as_mut() {
                            if *h {
                                lb.film_hover = Some(i);
                            } else if lb.film_hover == Some(i) {
                                lb.film_hover = None;
                            }
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this: &mut GamePage, _, _, cx| {
                        this.lightbox_navigate(i);
                        cx.notify();
                    }))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                if let Some(image) = image {
                                    let rect = super::content::cover_rect(bounds, image.aspect());
                                    let _ = window.paint_image(
                                        bounds,
                                        rect,
                                        Corners::all(px(6.)),
                                        0.0,
                                        image.image.still(),
                                        0,
                                        false,
                                    );
                                }
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .when(video, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .size(px(26.))
                                        .rounded_full()
                                        .bg(black(0.6))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            svg()
                                                .path(icon("play-fill"))
                                                .size(px(12.))
                                                .text_color(white(1.0)),
                                        ),
                                ),
                        )
                    })
                    // the opacity as a veil of the backdrop, and the 2px border
                    // (0.2s)
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(6.))
                            .border_2()
                            .border_color(border)
                            .bg(black(1.0 - opacity))
                            .transitions(|t| {
                                t.bg(millis(200).with_easing(ease))
                                    .border_color(millis(200).with_easing(ease))
                            }),
                    ),
            );
        }
        let exit = fullscreen.then(|| {
            tooltip::attach(
                corner_button("lightbox-exit-fullscreen", "corners-in", 64.0, 34.0).on_click(
                    cx.listener(|this: &mut GamePage, _, _, cx| {
                        this.lightbox_toggle_fullscreen(Instant::now());
                        cx.notify();
                    }),
                ),
                "lightbox-exit-fullscreen",
                format!("{} (F)", crate::app::tr("game_details.exit_fullscreen")),
                Place::Top,
            )
            .absolute()
            .right(px(24.))
            .top(px(20.))
        });
        div()
            .id("lightbox-film")
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(104.))
            .when(fullscreen, |d| {
                d.bg(linear_gradient(
                    0.,
                    linear_color_stop(black(0.75), 0.),
                    linear_color_stop(black(0.0), 1.),
                ))
            })
            .when(chrome_t < 0.999, |d| d.opacity(chrome_t))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_hover(cx.listener(|this: &mut GamePage, h: &bool, _, cx| {
                if let Some(lb) = this.lightbox.as_mut() {
                    lb.over_chrome[1] = *h;
                    lb.wake(Instant::now());
                }
                cx.notify();
            }))
            // the vertical wheel scrolls the strip sideways, 1:1
            .on_scroll_wheel(cx.listener(
                |this: &mut GamePage, ev: &gpui::ScrollWheelEvent, _, cx| {
                    let (dx, dy) = match ev.delta {
                        gpui::ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y)),
                        gpui::ScrollDelta::Lines(l) => (
                            l.x * crate::scroll::PX_PER_LINE,
                            l.y * crate::scroll::PX_PER_LINE,
                        ),
                    };
                    if let Some(lb) = this.lightbox.as_mut() {
                        let (delta, max, now) = (-(dx + dy), lb.film_max, Instant::now());
                        if ev.delta.precise() {
                            let offset = lb.film_scroll.offset(now) + delta;
                            lb.film_scroll.set(offset.clamp(0.0, max));
                        } else {
                            lb.film_scroll.towards(delta, max, now);
                        }
                    }
                    cx.stop_propagation();
                    cx.notify();
                },
            ))
            .child(
                div()
                    .absolute()
                    .left(px(24.))
                    .top(px(16.))
                    .w(px(film_w))
                    .h(px(72.))
                    .overflow_hidden()
                    .children(thumbs),
            )
            .children(exit)
            .into_any_element()
    }
}

/// The viewer's icon and nav buttons: a 1px border, the rest
/// tint (white .12 on hover, 0.15s); hidden it fades (0.3s) and shrinks to
/// 0.6 (0.2s ease-out-quint): `transform: scale()` around its center.
pub(crate) fn circle_button(
    id: &'static str,
    glyph: &'static str,
    size_px: f32,
    icon_px: f32,
    rest: gpui::Rgba,
    alpha: f32,
    scale: f32,
) -> gpui::Stateful<gpui::Div> {
    let s = 0.6 + 0.4 * scale;
    div()
        .id(id)
        .size(px(size_px))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .id(SharedString::from(format!("{id}-face")))
                .size(px(size_px))
                .map(|d| crate::components::grow::scaled(d, s))
                .rounded_full()
                .border_1()
                .border_color(theme::border())
                .bg(rest)
                .transitions(|t| t.bg(millis(150).with_easing(ease)))
                .when(alpha > 0.5, |d| {
                    d.hover(|s| s.bg(white(0.12))).cursor_pointer()
                })
                .when(alpha < 0.999, |d| d.opacity(alpha))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon(glyph))
                        .size(px(icon_px))
                        .text_color(hex(theme::MUTED)),
                ),
        )
}

/// A corner button: a square that tints white .1 on hover (0.15s).
pub(crate) fn corner_button(
    id: &'static str,
    glyph: &'static str,
    size_px: f32,
    icon_px: f32,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(size_px))
        .rounded(px(6.))
        .bg(white(0.0))
        .transitions(|t| t.bg(millis(150).with_easing(ease)))
        .hover(|s| s.bg(white(0.1)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            svg()
                .path(icon(glyph))
                .size(px(icon_px))
                .text_color(white(1.0)),
        )
}

fn contain(b: Bounds<gpui::Pixels>, aspect: f32) -> Bounds<gpui::Pixels> {
    let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
    let (w, h) = if aspect > bw / bh {
        (bw, bw / aspect)
    } else {
        (bh * aspect, bh)
    };
    Bounds {
        origin: point(
            b.origin.x + px((bw - w) / 2.0),
            b.origin.y + px((bh - h) / 2.0),
        ),
        size: size(px(w), px(h)),
    }
}
