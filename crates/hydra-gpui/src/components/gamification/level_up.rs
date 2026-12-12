//! The Slam level-up overlay over the whole window, under the toasts and
//! confetti. It fades in (0.35s), the number slams in (slam.rs), the tag
//! fades in at 1.3s and Continue rises at 2.2s; "Click to skip" shows from
//! 0.4s. A click anywhere skips to the resting frame, Enter / Space skip
//! and then work as Continue, Escape closes. Reduced motion starts at the
//! resting frame.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, FontWeight, Global, InteractiveElement,
    IntoElement, KeyDownEvent, MotionDurationExt, ParentElement, Render, RenderImage,
    StatefulInteractiveElement, Styled, Window, div, img, millis, prelude::*, px,
};

use super::reduced_motion;
use super::slam::{self, Slam};
use crate::app::tr;
use crate::app::tr_with;
use crate::images::render_image;
use crate::theme::{self, hex, white};

const TAG_HEIGHT: f32 = 22.0;
const FOOTER_HEIGHT: f32 = 40.0;
/// The glow layers' gradient textures (their side).
const GLOW_SIDE: u32 = 256;

struct Shown {
    level: i64,
    started: Instant,
    reduced: bool,
    /// the slam jumped to its resting frame
    finished: bool,
    /// skipped: the hint goes, the tag and footer show at once
    skipped: bool,
    /// skipped, or the footer has risen; Enter now closes
    ended: bool,
    slam: Slam,
    hover: f32,
    hover_target: f32,
    last_frame: Instant,
    image: Option<Arc<RenderImage>>,
    image_key: String,
    frame: (f32, f32, f32, f32),
    glows: Vec<slam::Glow>,
    focus: Option<FocusHandle>,
}

pub struct LevelUp {
    shown: Option<Shown>,
    /// the four glow gradients (made once)
    glow_textures: Vec<Arc<RenderImage>>,
    /// textures to drop with the next window (a closed overlay's last)
    stale: Vec<Arc<RenderImage>>,
}

struct LevelUpGlobal(Entity<LevelUp>);

impl Global for LevelUpGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|_| LevelUp {
        shown: None,
        glow_textures: Vec::new(),
        stale: Vec::new(),
    });
    cx.set_global(LevelUpGlobal(entity));
}

/// The overlay while it shows (the shell's window layer).
pub fn entity(cx: &App) -> Option<Entity<LevelUp>> {
    cx.try_global::<LevelUpGlobal>()
        .map(|g| g.0.clone())
        .filter(|e| {
            let e = e.read(cx);
            e.shown.is_some() || !e.stale.is_empty()
        })
}

/// Shows the level-up overlay for `level`.
pub fn show(level: i64, cx: &mut App) {
    let Some(entity) = cx.try_global::<LevelUpGlobal>().map(|g| g.0.clone()) else {
        return;
    };
    let reduced = reduced_motion();
    entity.update(cx, |state, cx| {
        if let Some(old) = state.shown.take() {
            state.stale.extend(old.image);
        }
        let now = Instant::now();
        state.shown = Some(Shown {
            level,
            started: now,
            reduced,
            finished: reduced,
            skipped: reduced,
            ended: reduced,
            slam: Slam::new(&level.to_string()),
            hover: 0.0,
            hover_target: 0.0,
            last_frame: now,
            image: None,
            image_key: String::new(),
            frame: (0.0, 0.0, 0.0, 0.0),
            glows: Vec::new(),
            focus: None,
        });
        cx.notify();
    });
    cx.refresh_windows();
}

/// HYDRA_DEV_LEVEL_UP=<level>: open the overlay a moment after start (dev).
pub fn dev_hook(cx: &mut App) {
    let Some(level) = std::env::var("HYDRA_DEV_LEVEL_UP")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
    else {
        return;
    };
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_secs(2))
            .await;
        let _ = cx.update(|cx| show(level, cx));
    })
    .detach();
}

/// A radial gradient (stops: 1 at the center, 0.35 at 45%, 0 at the edge)
/// in one color, straight alpha.
pub(crate) fn glow_texture(rgb: [u8; 3]) -> Arc<RenderImage> {
    let side = GLOW_SIDE;
    let half = side as f32 / 2.0;
    let mut image = image::RgbaImage::new(side, side);
    for (x, y, p) in image.enumerate_pixels_mut() {
        let d = ((x as f32 + 0.5 - half).powi(2) + (y as f32 + 0.5 - half).powi(2)).sqrt() / half;
        let a = if d <= 0.45 {
            1.0 + (0.35 - 1.0) * d / 0.45
        } else if d < 1.0 {
            0.35 * (1.0 - (d - 0.45) / 0.55)
        } else {
            0.0
        };
        p.0 = [rgb[0], rgb[1], rgb[2], (a * 255.0).round() as u8];
    }
    render_image(image)
}

impl LevelUp {
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(shown) = self.shown.take() {
            self.stale.extend(shown.image);
        }
        cx.notify();
        cx.refresh_windows();
    }

    fn skip(&mut self, cx: &mut Context<Self>) {
        if let Some(shown) = self.shown.as_mut()
            && !shown.ended
        {
            shown.skipped = true;
            shown.ended = true;
            shown.finished = true;
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => self.close(cx),
            "enter" | "space" => {
                if self.shown.as_ref().is_some_and(|s| s.ended) {
                    self.close(cx);
                } else {
                    self.skip(cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for LevelUp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.stale.drain(..) {
            let _ = window.drop_image(image);
        }
        if self.glow_textures.is_empty() {
            self.glow_textures = slam::GLOW_LAYERS
                .iter()
                .map(|&(_, _, position)| glow_texture(slam::ramp(position)))
                .collect();
        }
        let Some(shown) = self.shown.as_mut() else {
            return div().into_any_element();
        };
        let now = Instant::now();
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        let elapsed = now.duration_since(shown.started).as_secs_f32();
        // the hover glow eases in (0.24s) and out (0.48s)
        let dt = now
            .duration_since(shown.last_frame)
            .as_secs_f32()
            .min(slam::MAX_FRAME_DELTA_SECONDS);
        shown.last_frame = now;
        let tau = if shown.hover_target > shown.hover {
            slam::HOVER_IN_SECONDS
        } else {
            slam::HOVER_OUT_SECONDS
        };
        shown.hover += (shown.hover_target - shown.hover) * (1.0 - (-dt / tau).exp());
        let u = if shown.finished {
            slam::END
        } else {
            slam::bridged(elapsed)
        };
        let (tag_top, number_offset, footer_top) =
            slam::layout(width, height, TAG_HEIGHT, FOOTER_HEIGHT);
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
        // the footer's rise ends: Enter now closes
        let footer_t = if shown.skipped || shown.reduced {
            1.0
        } else {
            ((elapsed - 2.2) / 0.45).clamp(0.0, 1.0)
        };
        if footer_t >= 1.0 {
            shown.ended = true;
        }
        let animating = !shown.reduced
            && (u < slam::END || elapsed < 2.7 || (shown.hover - shown.hover_target).abs() > 0.001);
        if animating {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let focus = shown.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        if !focus.is_focused(window) {
            window.focus(&focus, cx);
        }
        let reduced = shown.reduced;
        let skipped = shown.skipped;
        // keyframes with their delays (fill-mode both)
        let fade = |delay: f32, duration: f32, curve: fn(f32) -> f32| -> f32 {
            if reduced {
                return 1.0;
            }
            curve(((elapsed - delay) / duration).clamp(0.0, 1.0))
        };
        let root_opacity = fade(0.0, 0.35, theme::ease_out);
        let tag_opacity = if skipped {
            1.0
        } else {
            fade(1.3, 0.4, theme::ease_out)
        };
        let footer_k = if reduced || skipped {
            1.0
        } else {
            theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, footer_t)
        };
        let skip_opacity = fade(0.4, 0.3, theme::ease_out);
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
        let level = shown.level;
        div()
            .id("level-up")
            .track_focus(&focus)
            .size_full()
            .relative()
            .overflow_hidden()
            // modal: nothing under it takes the pointer
            .map(crate::overlay::block_presses)
            .opacity(root_opacity)
            .backdrop_blur(px(10.))
            .bg(theme::rgba8(4, 4, 6, 0.94))
            .cursor_pointer()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|state, _, window, cx| {
                    if let Some(focus) = state.shown.as_ref().and_then(|s| s.focus.clone()) {
                        window.focus(&focus, cx);
                    }
                }),
            )
            .on_key_down(cx.listener(|state, ev: &KeyDownEvent, _, cx| state.on_key(ev, cx)))
            .on_click(cx.listener(|state, _, _, cx| state.skip(cx)))
            .on_hover(cx.listener(|state, hovered: &bool, _, cx| {
                if let Some(shown) = state.shown.as_mut() {
                    shown.hover_target = if *hovered { 1.0 } else { 0.0 };
                    cx.notify();
                }
            }))
            // the screen reader title (level_up_title) has no visual
            .children(glows)
            .children(number)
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
                            .bg(white(0.08))
                            .text_color(hex(theme::MUTED))
                            .text_size(px(theme::HINT_SIZE))
                            .line_height(px(TAG_HEIGHT))
                            .font_weight(FontWeight::MEDIUM)
                            .child(tr("user_profile.level_up_tag")),
                    ),
            )
            .when(footer_t > 0.0 || reduced, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(footer_top + 14.0 * (1.0 - footer_k)))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .opacity(footer_k)
                        .child(
                            div()
                                .id("level-up-continue")
                                .h(px(FOOTER_HEIGHT))
                                .px(px(16.))
                                .flex()
                                .items_center()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(hex(theme::MUTED))
                                .bg(hex(theme::MUTED))
                                .text_color(hex(theme::DARK_BACKGROUND))
                                .text_size(px(theme::BODY_SIZE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .hover(|s| s.bg(hex(0xdadbe1)))
                                .transitions(|t| t.bg(millis(200).with_easing(theme::ease)))
                                .on_hover(cx.listener(|state, hovered: &bool, _, cx| {
                                    // entering the button leaves the canvas under it
                                    if let Some(shown) = state.shown.as_mut() {
                                        shown.hover_target = if *hovered { 0.0 } else { 1.0 };
                                        cx.notify();
                                    }
                                }))
                                .on_click(cx.listener(|state, _, _, cx| {
                                    cx.stop_propagation();
                                    state.close(cx);
                                }))
                                .child(tr("user_profile.level_up_continue")),
                        ),
                )
            })
            .when(!skipped, |d| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(20.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .opacity(skip_opacity)
                        .text_color(hex(theme::SUBTLE))
                        .text_size(px(theme::SMALL_SIZE))
                        .child(tr("user_profile.level_up_skip")),
                )
            })
            .child(div().absolute().size_0().overflow_hidden().child(tr_with(
                "user_profile.level_up_title",
                &[("level", level.into())],
            )))
            .into_any_element()
    }
}
