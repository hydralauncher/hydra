//! A big leaderboard moment over the whole window (a modal: the app under it
//! takes no pointer or keys). The backdrop (rgba(5, 5, 6, .9) under a radial
//! gradient from rgba(34, 199, 238, .12) at 50% 38% to the same dark at 60%,
//! 8px backdrop blur) fades in over 0.35s; the rank slams in like the
//! level-up's number (`gamification::slam` draws it, hover glow included);
//! the tag fades in at 1.3s (0.4s), the card rises at 2.02s and the buttons
//! at 2.2s (0.45s, cubic-bezier(0.33, 1, 0.68, 1), from 14px down). The
//! tag, number and foot are placed as one centered group
//! (`gamification::slam::layout`). Close has the focus; Tab and Shift+Tab
//! stay on the two buttons; Escape closes. No skip and no timeout. Queued
//! slams show one after another.

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Context, ElementTransform, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, MotionDurationExt, ObjectFit, ParentElement, Render, RenderImage,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, millis, prelude::*, px,
};

use super::{Item, board_label};
use crate::app;
use crate::components::focus::{FocusNext, FocusPrevious, keyboard_button};
use crate::components::gamification::level_up::glow_texture;
use crate::components::gamification::reduced_motion;
use crate::components::gamification::slam::{self, Slam};
use crate::images::render_image;
use crate::theme::{self, hex, rgba8, white};

const TAG_HEIGHT: f32 = 22.0;
const LOGO_HEIGHT: f32 = 56.0;
const LOGO_MAX_WIDTH: f32 = 240.0;
/// The backdrop's gradient texture: one texel per 4 CSS px, stretched.
const BACKDROP_STEP: f32 = 4.0;

struct Shown {
    item: Item,
    tag: String,
    board: String,
    meta: String,
    label: String,
    /// the game has a logo (the 56px row is kept while it loads)
    has_logo: bool,
    logo: Option<Arc<RenderImage>>,
    started: Instant,
    reduced: bool,
    slam: Slam,
    hover: f32,
    in_root: bool,
    in_foot: bool,
    last_frame: Instant,
    image: Option<Arc<RenderImage>>,
    image_key: String,
    frame: (f32, f32, f32, f32),
    glows: Vec<slam::Glow>,
    root_focus: FocusHandle,
    close_focus: FocusHandle,
    view_focus: FocusHandle,
    /// the focus before the slam (given back when it closes)
    previous_focus: Option<FocusHandle>,
    focused: bool,
    /// the foot's laid-out height (the frame before)
    foot_height: Rc<Cell<f32>>,
}

#[derive(Default)]
pub struct SlamLayer {
    queue: VecDeque<(Item, Option<String>)>,
    shown: Option<Shown>,
    glow_textures: Vec<Arc<RenderImage>>,
    backdrop: Option<(Arc<RenderImage>, (u32, u32))>,
    stale: Vec<Arc<RenderImage>>,
}

impl SlamLayer {
    pub fn visible(&self) -> bool {
        self.shown.is_some() || !self.stale.is_empty()
    }

    fn show_next(&mut self, cx: &mut Context<Self>) {
        let Some((item, logo_url)) = self.queue.pop_front() else {
            return;
        };
        let i18n = app::i18n();
        let info = &item.info;
        let tag = i18n.t(match info.moment {
            Some("leader") => "notifications_page.leaderboard_slam_leader",
            Some("top100") => "notifications_page.leaderboard_slam_top100",
            _ => "notifications_page.leaderboard_slam_up",
        });
        let board = board_label(info);
        let scope = i18n.t(&format!(
            "notifications_page.leaderboard_scope_{}",
            if info.friends { "friends" } else { "global" }
        ));
        let meta = match info.previous_rank {
            None => i18n.t_with(
                "notifications_page.leaderboard_slam_meta",
                &[("scope", scope.into())],
            ),
            Some(previous) => i18n.t_with(
                "notifications_page.leaderboard_slam_meta_previous",
                &[("scope", scope.into()), ("previousRank", previous.into())],
            ),
        };
        let label = i18n.t_with(
            "notifications_page.leaderboard_slam_label",
            &[
                ("tag", tag.clone().into()),
                ("rank", info.rank.into()),
                ("board", board.clone().into()),
            ],
        );
        let reduced = reduced_motion();
        let now = Instant::now();
        let has_logo = logo_url.is_some();
        if let Some(url) = logo_url {
            let weak = cx.weak_entity();
            let id = item.id.clone();
            let device = (LOGO_MAX_WIDTH * app::scale()).ceil() as u32;
            crate::images::load_max_width(url, device, move |image, cx| {
                let _ = weak.update(cx, |layer, cx| match layer.shown.as_mut() {
                    Some(shown) if shown.item.id == id => {
                        shown.logo = Some(image);
                        cx.notify();
                    }
                    _ => {}
                });
            });
        }
        let estimate = 136.0 + if has_logo { LOGO_HEIGHT + 4.0 } else { 0.0 };
        self.shown = Some(Shown {
            slam: Slam::new(&format!("#{}", info.rank)),
            item,
            tag,
            board,
            meta,
            label,
            has_logo,
            logo: None,
            started: now,
            reduced,
            hover: 0.0,
            in_root: false,
            in_foot: false,
            last_frame: now,
            image: None,
            image_key: String::new(),
            frame: (0.0, 0.0, 0.0, 0.0),
            glows: Vec::new(),
            root_focus: cx.focus_handle(),
            close_focus: cx.focus_handle(),
            view_focus: cx.focus_handle(),
            previous_focus: None,
            focused: false,
            foot_height: Rc::new(Cell::new(estimate)),
        });
        cx.notify();
    }

    /// The next queued one shows; the focus goes back.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.take() else {
            return;
        };
        self.stale.extend(shown.image.into_iter().chain(shown.logo));
        if let Some(previous) = shown.previous_focus {
            window.focus(&previous, cx);
        }
        self.show_next(cx);
        if self.shown.is_none()
            && let Some((backdrop, _)) = self.backdrop.take()
        {
            self.stale.push(backdrop);
        }
        cx.notify();
        cx.refresh_windows();
    }

    fn view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.shown.as_ref().map(|s| s.item.clone()) else {
            return;
        };
        self.close(window, cx);
        cx.defer(move |cx| super::open(&item, cx));
    }

    /// The focus trap: Tab and Shift+Tab move between Close and View
    /// leaderboard, and back into the slam from anywhere else.
    fn cycle(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_ref() else {
            return;
        };
        let (close, view) = (shown.close_focus.clone(), shown.view_focus.clone());
        let next = if close.is_focused(window) {
            view
        } else if view.is_focused(window) {
            close
        } else if forward {
            close
        } else {
            view
        };
        window.focus(&next, cx);
    }

    fn update_hover(&mut self, cx: &mut Context<Self>) {
        if self.shown.is_some() {
            cx.notify();
        }
    }
}

/// The slam waits its turn.
pub fn push(entity: &Entity<SlamLayer>, item: Item, logo_url: Option<String>, cx: &mut gpui::App) {
    entity.update(cx, |layer, cx| {
        layer.queue.push_back((item, logo_url));
        if layer.shown.is_none() {
            layer.show_next(cx);
        }
    });
    cx.refresh_windows();
}

/// The backdrop's two layers flattened into one texture: the radial
/// gradient (circle at 50% 38%, farthest-corner: rgba(34, 199, 238, .12) to
/// rgba(5, 5, 6, .9) at 60%, interpolated premultiplied) over rgba(5, 5, 6,
/// .9).
fn backdrop_texture(width: f32, height: f32) -> Arc<RenderImage> {
    render_image(backdrop_pixels(width, height))
}

fn backdrop_pixels(width: f32, height: f32) -> image::RgbaImage {
    let w = (width / BACKDROP_STEP).ceil().max(1.0) as u32;
    let h = (height / BACKDROP_STEP).ceil().max(1.0) as u32;
    let (cx, cy) = (width * 0.5, height * 0.38);
    let radius = (cx.max(width - cx).powi(2) + cy.max(height - cy).powi(2)).sqrt() * 0.6;
    let inner = ([34.0, 199.0, 238.0], 0.12_f32);
    let outer = ([5.0, 5.0, 6.0], 0.9_f32);
    let mut image = image::RgbaImage::new(w, h);
    for (x, y, p) in image.enumerate_pixels_mut() {
        let px_x = (x as f32 + 0.5) * width / w as f32;
        let px_y = (y as f32 + 0.5) * height / h as f32;
        let t = (((px_x - cx).powi(2) + (px_y - cy).powi(2)).sqrt() / radius.max(1.0)).min(1.0);
        let a = inner.1 + (outer.1 - inner.1) * t;
        let mut out = [0.0_f32; 3];
        for c in 0..3 {
            // the gradient (premultiplied), then over the flat layer
            let top = inner.0[c] * inner.1 + (outer.0[c] * outer.1 - inner.0[c] * inner.1) * t;
            out[c] = top + outer.0[c] * outer.1 * (1.0 - a);
        }
        let alpha = a + outer.1 * (1.0 - a);
        p.0 = [
            (out[0] / alpha).round().clamp(0.0, 255.0) as u8,
            (out[1] / alpha).round().clamp(0.0, 255.0) as u8,
            (out[2] / alpha).round().clamp(0.0, 255.0) as u8,
            (alpha * 255.0).round() as u8,
        ];
    }
    image
}

fn button(
    id: &'static str,
    label: String,
    primary: bool,
    focus: &FocusHandle,
) -> gpui::Stateful<gpui::Div> {
    keyboard_button(
        div()
            .id(id)
            .track_focus(focus)
            .h(px(40.))
            .px(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .border_1()
            .border_color(hex(theme::MUTED))
            .whitespace_nowrap()
            .text_size(px(theme::BODY_SIZE))
            .cursor_pointer()
            .map(|d| {
                if primary {
                    d.bg(hex(theme::MUTED))
                        .text_color(hex(theme::DARK_BACKGROUND))
                        .font_weight(FontWeight::SEMIBOLD)
                        .hover(|s| s.bg(hex(0xdadbe1)))
                } else {
                    d.bg(rgba8(13, 13, 13, 0.4))
                        .text_color(hex(theme::MUTED))
                        .hover(|s| s.bg(white(0.08)))
                }
            })
            .transitions(|t| t.bg(millis(200).with_easing(theme::ease)))
            .child(label),
    )
}

impl Render for SlamLayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.stale.drain(..) {
            let _ = window.drop_image(image);
        }
        if self.shown.is_none() {
            return div().into_any_element();
        }
        if self.glow_textures.is_empty() {
            self.glow_textures = slam::GLOW_LAYERS
                .iter()
                .map(|&(_, _, position)| glow_texture(slam::ramp(position)))
                .collect();
        }
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        let size_key = (width.round() as u32, height.round() as u32);
        if self
            .backdrop
            .as_ref()
            .is_none_or(|(_, key)| *key != size_key)
        {
            if let Some((old, _)) = self.backdrop.take() {
                let _ = window.drop_image(old);
            }
            self.backdrop = Some((backdrop_texture(width, height), size_key));
        }
        let backdrop = self.backdrop.as_ref().map(|(b, _)| b.clone());
        let shown = self.shown.as_mut().unwrap();
        let now = Instant::now();
        let elapsed = now.duration_since(shown.started).as_secs_f32();
        // the hover glow eases in (0.24s) and out (0.48s)
        let dt = now
            .duration_since(shown.last_frame)
            .as_secs_f32()
            .min(slam::MAX_FRAME_DELTA_SECONDS);
        shown.last_frame = now;
        let hover_target = if shown.in_root && !shown.in_foot {
            1.0
        } else {
            0.0
        };
        let tau = if hover_target > shown.hover {
            slam::HOVER_IN_SECONDS
        } else {
            slam::HOVER_OUT_SECONDS
        };
        shown.hover += (hover_target - shown.hover) * (1.0 - (-dt / tau).exp());
        let u = if shown.reduced {
            slam::END
        } else {
            slam::bridged(elapsed)
        };
        let (tag_top, number_offset, foot_top) =
            slam::layout(width, height, TAG_HEIGHT, shown.foot_height.get());
        let scale_factor = window.scale_factor();
        let key = format!(
            "{u:.2}|{:.3}|{number_offset}|{width}x{height}@{scale_factor}",
            shown.hover
        );
        if key != shown.image_key {
            shown.image_key = key;
            let frame = shown
                .slam
                .draw(u, shown.hover, width, height, number_offset, scale_factor);
            if let Some(old) = shown.image.take() {
                let _ = window.drop_image(old);
            }
            shown.image = frame.image.map(render_image);
            shown.frame = (frame.x, frame.y, frame.w, frame.h);
            shown.glows = frame.glows;
        }
        let reduced = shown.reduced;
        let animating = !reduced
            && (u < slam::END || elapsed < 2.65 || (shown.hover - hover_target).abs() > 0.001);
        if animating {
            window.request_animation_frame();
            crate::shell::animating();
        }
        // Close takes the focus, after noting the focus to give back
        if !shown.focused {
            shown.focused = true;
            shown.previous_focus = window.focused(cx);
            window.focus(&shown.close_focus, cx);
        }
        let fade = |delay: f32, duration: f32, curve: fn(f32) -> f32| -> f32 {
            if reduced {
                return 1.0;
            }
            curve(((elapsed - delay) / duration).clamp(0.0, 1.0))
        };
        let rise = |delay: f32| -> f32 {
            if reduced {
                return 1.0;
            }
            theme::cubic_bezier(
                0.33,
                1.0,
                0.68,
                1.0,
                ((elapsed - delay) / 0.45).clamp(0.0, 1.0),
            )
        };
        let root_opacity = fade(0.0, 0.35, theme::ease_out);
        let tag_opacity = fade(1.3, 0.4, theme::ease_out);
        let (card_k, actions_k) = (rise(2.02), rise(2.2));
        let risen = |d: gpui::Div, k: f32| {
            d.when(k < 1.0, |d| {
                d.opacity(k)
                    .transform(ElementTransform::translate(px(0.), px(14.0 * (1.0 - k))))
            })
        };
        let glows = shown.glows.iter().map(|g| {
            let side = g.radius * 2.0;
            img(self.glow_textures[g.layer].clone())
                .absolute()
                .left(px(g.x - g.radius))
                .top(px(g.y - g.radius))
                .size(px(side))
                .opacity(g.alpha.clamp(0.0, 1.0))
        });
        let (fx, fy, fw, fh) = shown.frame;
        let number = shown.image.clone().map(|image| {
            img(image)
                .absolute()
                .left(px(fx))
                .top(px(fy))
                .w(px(fw))
                .h(px(fh))
        });
        let logo = shown.has_logo.then(|| match shown.logo.clone() {
            Some(logo) => {
                let size = logo.size(0);
                let aspect = size.width.0 as f32 / (size.height.0 as f32).max(1.0);
                img(logo)
                    .h(px(LOGO_HEIGHT))
                    .w(px((LOGO_HEIGHT * aspect).min(LOGO_MAX_WIDTH)))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element()
            }
            None => div().h(px(LOGO_HEIGHT)).into_any_element(),
        });
        let foot_height = shown.foot_height.clone();
        let foot = div()
            .id("leaderboard-slam-foot")
            .absolute()
            .top(px(foot_top))
            .left_0()
            .right_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(20.))
            .on_hover(cx.listener(|layer, hovered: &bool, _, cx| {
                if let Some(shown) = layer.shown.as_mut() {
                    shown.in_foot = *hovered;
                }
                layer.update_hover(cx);
            }))
            .child(
                gpui::canvas(
                    move |b, _, cx| {
                        let h = f32::from(b.size.height);
                        if (foot_height.get() - h).abs() > 0.5 {
                            foot_height.set(h);
                            cx.refresh_windows();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(risen(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .py(px(12.))
                    .px(px(24.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::border())
                    .bg(theme::with_alpha(hex(theme::BACKGROUND), 0.9))
                    .children(logo)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .line_height(px(26.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(shown.board.clone()),
                            )
                            .children(super::icon::rank_chip(&shown.item.info)),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(shown.meta.clone()),
                    ),
                card_k,
            ))
            .child(risen(
                div()
                    .mt(px(4.))
                    .flex()
                    .gap(px(8.))
                    .child(
                        button(
                            "leaderboard-slam-close",
                            app::i18n().t("notifications_page.leaderboard_close"),
                            false,
                            &shown.close_focus,
                        )
                        .on_click(cx.listener(|layer, _, window, cx| layer.close(window, cx))),
                    )
                    .child(
                        button(
                            "leaderboard-slam-view",
                            app::i18n().t("notifications_page.leaderboard_view_ranking"),
                            true,
                            &shown.view_focus,
                        )
                        .on_click(cx.listener(|layer, _, window, cx| layer.view(window, cx))),
                    ),
                actions_k,
            ));
        let root_focus = shown.root_focus.clone();
        div()
            .id("leaderboard-slam")
            .track_focus(&root_focus)
            .size_full()
            .relative()
            .overflow_hidden()
            // modal: nothing under it takes the pointer
            .map(crate::overlay::block_presses)
            .opacity(root_opacity)
            .backdrop_blur(px(8.))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|layer, _, window, cx| {
                    // a press outside the buttons keeps the keys in the slam
                    if let Some(shown) = layer.shown.as_ref()
                        && !shown.close_focus.is_focused(window)
                        && !shown.view_focus.is_focused(window)
                    {
                        window.focus(&shown.root_focus.clone(), cx);
                    }
                }),
            )
            .on_key_down(cx.listener(|layer, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    layer.close(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_action(
                cx.listener(|layer, _: &FocusNext, window, cx| layer.cycle(true, window, cx)),
            )
            .on_action(
                cx.listener(|layer, _: &FocusPrevious, window, cx| layer.cycle(false, window, cx)),
            )
            .on_hover(cx.listener(|layer, hovered: &bool, _, cx| {
                if let Some(shown) = layer.shown.as_mut() {
                    shown.in_root = *hovered;
                }
                layer.update_hover(cx);
            }))
            .children(backdrop.map(|b| img(b).absolute().inset_0().size_full()))
            // the screen reader title (leaderboard_slam_label) has no visual
            .child(
                div()
                    .absolute()
                    .size_0()
                    .overflow_hidden()
                    .child(shown.label.clone()),
            )
            .child(
                div()
                    .absolute()
                    .top(px(tag_top))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .opacity(tag_opacity)
                    .child(
                        div()
                            .px(px(8.))
                            .rounded(px(4.))
                            .bg(white(0.1))
                            .text_color(hex(theme::MUTED))
                            .text_size(px(theme::HINT_SIZE))
                            .line_height(px(TAG_HEIGHT))
                            .font_weight(FontWeight::MEDIUM)
                            .child(shown.tag.clone()),
                    ),
            )
            .children(glows)
            .children(number)
            .child(foot)
            .into_any_element()
    }
}
