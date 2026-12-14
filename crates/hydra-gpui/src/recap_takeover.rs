use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, FontWeight, Global, HighlightStyle,
    InteractiveElement, IntoElement, ParentElement, Render, RenderImage, SharedString,
    StatefulInteractiveElement, Styled, StyledText, Window, actions, canvas, div, px, svg,
};
use hydra_core::api::HydraApi;
use hydra_core::api::Options;
use hydra_db::keys;
use hydra_media::clip::Clip;
use serde_json::{Value, json};

use crate::app::{self, tr};
use crate::components::focus::{FocusNext, FocusPrevious};
use crate::theme::{self, Tween, black, ease, hex, white};
use crate::ui_thread;

static VIDEO: &[u8] = include_bytes!("../assets/recap/recap-2026-takeover.webm");
static POSTER: &[u8] = include_bytes!("../assets/recap/recap-2026-takeover-poster.webp");
const RECAP_URL: &str = "https://hydrarecap.com";
const VIEWED_BADGE: &str = "HYDRA_2026_RECAP";
const FEATURE: &str = "RECAP_2026_TAKEOVER";
const FEATURES_WAIT: u32 = 30;
const START_DELAY: Duration = Duration::from_secs(4);
const RETRY: Duration = Duration::from_secs(2);

const STAGE_W: f32 = 1920.;
const STAGE_H: f32 = 1080.;
const FADE_MS: f32 = 240.;

const COPY_X: f32 = 128.;
const KICKER_A: (f32, f32) = (150.36, 152.05);
const KICKER_B_RIGHT: f32 = 628.24;
const KICKER_LINE: f32 = 21.84;
const KICKER_SIZE: f32 = 16.64;
const BODY_Y: f32 = 496.9;
const BODY_W: f32 = 480.;
const FEATURE_TITLE_Y: f32 = 746.9;
const FEATURE_TEXT_Y: f32 = 771.7;
const FEATURE_X: [f32; 3] = [128., 388.66, 649.33];
const FEATURE_W: f32 = 228.66;
const ACTIONS_Y: f32 = 890.08;
const CLOSE: (f32, f32, f32) = (1828., 36., 52.);

const BODY_COLOR: u32 = 0xc0c1c7;
const FEATURE_TEXT_COLOR: u32 = 0xa8aab2;

actions!(recap_takeover, [CloseRecapTakeover]);

pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    vec![gpui::KeyBinding::new(
        "escape",
        CloseRecapTakeover,
        Some("RecapTakeover"),
    )]
}

pub struct RecapTakeover {
    open: bool,
    fade: Tween,
    focus: FocusHandle,
    buttons: [FocusHandle; 3],
    poster: Option<Arc<RenderImage>>,
    clip: Option<Arc<Clip>>,
    frame: Option<Arc<RenderImage>>,
    retired: Vec<Arc<RenderImage>>,
}

struct RecapTakeoverGlobal(Entity<RecapTakeover>);

impl Global for RecapTakeoverGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| RecapTakeover {
        open: false,
        fade: Tween::new(0.0, FADE_MS, ease),
        focus: cx.focus_handle(),
        buttons: [cx.focus_handle(), cx.focus_handle(), cx.focus_handle()],
        poster: None,
        clip: None,
        frame: None,
        retired: Vec::new(),
    });
    cx.set_global(RecapTakeoverGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<RecapTakeover>> {
    cx.try_global::<RecapTakeoverGlobal>().map(|g| g.0.clone())
}

pub fn schedule(cx: &mut App) {
    let forced = std::env::var_os("HYDRA_DEV_RECAP_TAKEOVER").is_some();
    if !forced && hydra_core::test_mode::account_writes_blocked() {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(START_DELAY).await;
        cx.update(|cx| check(forced, 0, cx));
    })
    .detach();
}

fn signed_in_user_id() -> Option<String> {
    app::user_details()
        .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
        .filter(|id| !id.is_empty() && app::api().is_logged_in())
}

pub fn open_recap() {
    let (db, api) = (app::db(), app::api());
    let refresh_token = db
        .get::<Value>(keys::AUTH)
        .and_then(|a| {
            a.get("refreshToken")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .filter(|t| !t.is_empty() && api.is_logged_in());
    std::thread::spawn(move || {
        let url = refresh_token
            .and_then(|refresh| signed_in_url(&api, &refresh))
            .unwrap_or_else(|| RECAP_URL.to_string());
        crate::services::checkout::open_external(&url);
    });
}

fn signed_in_url(api: &HydraApi, refresh_token: &str) -> Option<String> {
    let state = uuid::Uuid::new_v4().simple().to_string();
    let body = json!({
        "refreshToken": refresh_token,
        "redirectUri": format!("{RECAP_URL}/auth/callback?state={state}"),
    });
    let answer = api.post("/auth/partners/code", &body, Options::default());
    let code = match answer {
        Ok(answer) => answer.get("code").and_then(Value::as_str)?.to_string(),
        Err(error) => {
            log::warn!("recap takeover: no sign-in code ({error})");
            return None;
        }
    };
    Some(format!("{RECAP_URL}/auth/neo?code={code}&state={state}"))
}

fn check(forced: bool, attempt: u32, cx: &mut App) {
    if forced {
        show_when_free(None, cx);
        return;
    }
    if !crate::services::features::loaded() && attempt < FEATURES_WAIT {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(RETRY).await;
            cx.update(|cx| check(forced, attempt + 1, cx));
        })
        .detach();
        return;
    }
    if !crate::services::features::enabled(FEATURE) {
        return;
    }
    let Some(id) = signed_in_user_id() else {
        return;
    };
    let api = app::api();
    let generation = api.auth_generation();
    ui_thread::spawn(
        "recap-takeover",
        move || {
            let profile = api.get(&format!("/users/{id}"), &[], Options::default())?;
            let viewed = profile
                .get("badges")
                .and_then(Value::as_array)
                .is_some_and(|badges| badges.iter().any(|b| b.as_str() == Some(VIEWED_BADGE)));
            if viewed {
                return Ok(false);
            }
            api.get(&format!("/users/{id}/recap/2026"), &[], Options::default())
                .map(|_| true)
        },
        move |result: Result<bool, hydra_core::api::ApiError>, cx| match result {
            Ok(true) => show_when_free(Some(generation), cx),
            Ok(false) => {}
            Err(error) => log::info!("recap takeover: not shown ({error})"),
        },
    );
}

fn show_when_free(generation: Option<u64>, cx: &mut App) {
    if let Some(generation) = generation {
        let api = app::api();
        if !api.is_generation_current(generation) || !api.is_logged_in() {
            return;
        }
    }
    if crate::whats_new::startup_pending(cx) {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(RETRY).await;
            cx.update(|cx| show_when_free(generation, cx));
        })
        .detach();
        return;
    }
    if let Some(entity) = entity(cx) {
        entity.update(cx, |t, cx| t.show(cx));
    }
}

impl RecapTakeover {
    fn show(&mut self, cx: &mut Context<Self>) {
        if self.open {
            return;
        }
        self.open = true;
        let now = Instant::now();
        if theme::reduced_motion() {
            self.fade.jump(1.0);
        } else {
            self.fade.set(1.0, now);
        }
        self.load_poster(cx);
        if !theme::reduced_motion() {
            let weak = cx.entity().downgrade();
            let clip = Clip::start(VIDEO.to_vec(), STAGE_W as u32, move || {
                let weak = weak.clone();
                ui_thread::invoke(move |cx| {
                    let _ = weak.update(cx, |_, cx| cx.notify());
                });
            });
            self.clip = Some(Arc::new(clip));
        }
        cx.notify();
    }

    fn load_poster(&mut self, cx: &mut Context<Self>) {
        if self.poster.is_some() {
            return;
        }
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recap-takeover-poster",
            || {
                image::load_from_memory(POSTER)
                    .map_err(|error| log::warn!("recap takeover poster: {error}"))
                    .ok()
                    .map(|image| crate::images::render_image(image.to_rgba8()))
            },
            move |poster, cx| {
                let Some(poster) = poster else { return };
                let _ = weak.update(cx, |t, cx| {
                    t.poster = Some(poster);
                    cx.notify();
                });
            },
        );
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if !self.open || self.fade.target() == 0.0 {
            return;
        }
        if theme::reduced_motion() {
            self.fade.jump(0.0);
        } else {
            self.fade.set(0.0, Instant::now());
        }
        cx.notify();
    }

    fn cycle(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.buttons.len();
        let next = match self.buttons.iter().position(|b| b.is_focused(window)) {
            Some(i) if forward => (i + 1) % count,
            Some(i) => (i + count - 1) % count,
            None if forward => 0,
            None => count - 1,
        };
        window.focus(&self.buttons[next], cx);
    }

    fn see_recap(&mut self, cx: &mut Context<Self>) {
        open_recap();
        self.close(cx);
    }

    fn release(&mut self, window: &mut Window) {
        self.clip = None;
        let images = self
            .retired
            .drain(..)
            .chain(self.frame.take())
            .chain(self.poster.take());
        for image in images {
            let _ = window.drop_image(image);
        }
    }
}

fn label(text: SharedString, size: f32, scale: f32) -> gpui::Div {
    div()
        .text_size(px(size * scale))
        .line_height(px(size * 1.45 * scale))
        .child(text)
}

fn body_text(scale: f32) -> impl IntoElement {
    let lead = tr("recap_takeover.body_lead").to_string();
    let rest = tr("recap_takeover.body_rest").to_string();
    let text = format!("{lead} {rest}");
    let bold = HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        color: Some(theme::hsla(white(1.0))),
        ..Default::default()
    };
    div()
        .absolute()
        .left(px(COPY_X * scale))
        .top(px(BODY_Y * scale))
        .w(px(BODY_W * scale))
        .text_size(px(20. * scale))
        .line_height(px(30. * scale))
        .text_color(hex(BODY_COLOR))
        .child(StyledText::new(text).with_highlights([(0..lead.len(), bold)]))
}

fn feature(index: usize, title: &str, text: &str, scale: f32) -> impl IntoElement {
    div()
        .absolute()
        .left(px(FEATURE_X[index] * scale))
        .top(px(FEATURE_TITLE_Y * scale))
        .w(px(FEATURE_W * scale))
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(16. * scale))
                .line_height(px(20.8 * scale))
                .font_weight(FontWeight::BOLD)
                .text_color(white(1.0))
                .child(tr(title)),
        )
        .child(
            label(tr(text), 16., scale)
                .mt(px((FEATURE_TEXT_Y - FEATURE_TITLE_Y - 20.8) * scale))
                .text_color(hex(FEATURE_TEXT_COLOR)),
        )
}

impl Render for RecapTakeover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if !self.open {
            return div().into_any_element();
        }
        let opacity = self.fade.value(now);
        if self.fade.target() == 0.0 && !self.fade.running(now) {
            self.open = false;
            self.release(window);
            return div().into_any_element();
        }
        if self.fade.running(now) {
            window.request_animation_frame();
        }
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        if let Some(clip) = &self.clip
            && let Some(frame) = clip.take_frame()
            && let Some(old) = self
                .frame
                .replace(Arc::new(RenderImage::new(vec![image::Frame::new(frame)])))
        {
            self.retired.push(old);
        }
        if !self.focus.contains_focused(window, cx) && self.fade.target() == 1.0 {
            window.focus(&self.focus, cx);
        }

        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let scale = (vw / STAGE_W).min(vh / STAGE_H);
        let (sw, sh) = (STAGE_W * scale, STAGE_H * scale);
        let media = self.frame.clone().or_else(|| self.poster.clone());
        let clip = self.clip.clone();

        let kicker = |text: SharedString| {
            div()
                .text_size(px(KICKER_SIZE * scale))
                .line_height(px(KICKER_LINE * scale))
                .font_weight(FontWeight::MEDIUM)
                .text_color(white(1.0))
                .whitespace_nowrap()
                .child(text)
        };

        let ring = |i: usize| {
            if self.buttons[i].is_focused(window) {
                hex(crate::components::focus::FOCUS_RING)
            } else {
                black(0.0)
            }
        };
        let (go_ring, later_ring) = (ring(0), ring(1));
        let close_focused = self.buttons[2].is_focused(window);
        let close_border = if close_focused {
            hex(crate::components::focus::FOCUS_RING)
        } else {
            hex(0x424244)
        };

        let stage = div()
            .relative()
            .w(px(sw))
            .h(px(sh))
            .overflow_hidden()
            .bg(black(1.0))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        if let Some(clip) = &clip {
                            clip.seen();
                        }
                        let Some(media) = media else { return };
                        let _ = window.paint_image(
                            bounds,
                            bounds,
                            Default::default(),
                            0.0,
                            media,
                            0,
                            false,
                        );
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                kicker(tr("recap_takeover.kicker_a"))
                    .absolute()
                    .left(px(KICKER_A.0 * scale))
                    .top(px(KICKER_A.1 * scale)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(KICKER_A.1 * scale))
                    .left(px(0.))
                    .w(px(KICKER_B_RIGHT * scale))
                    .flex()
                    .justify_end()
                    .child(kicker(tr("recap_takeover.kicker_b"))),
            )
            .child(body_text(scale))
            .child(feature(
                0,
                "recap_takeover.card_title",
                "recap_takeover.card_description",
                scale,
            ))
            .child(feature(
                1,
                "recap_takeover.badge_title",
                "recap_takeover.badge_description",
                scale,
            ))
            .child(feature(
                2,
                "recap_takeover.share_title",
                "recap_takeover.share_description",
                scale,
            ))
            .child(
                div()
                    .absolute()
                    .left(px(COPY_X * scale))
                    .top(px(ACTIONS_Y * scale))
                    .flex()
                    .items_center()
                    .gap(px(20. * scale))
                    .child(
                        crate::components::focus::keyboard_button(
                            div().id("recap-takeover-go").track_focus(&self.buttons[0]),
                        )
                        .h(px(48. * scale))
                        .px(px(24. * scale))
                        .flex()
                        .items_center()
                        .gap(px(10. * scale))
                        .rounded(px(8. * scale))
                        .border_2()
                        .border_color(go_ring)
                        .bg(hex(0xf5f5f5))
                        .hover(|s| s.bg(white(1.0)))
                        .cursor_pointer()
                        .text_size(px(16. * scale))
                        .font_weight(FontWeight::BOLD)
                        .text_color(black(1.0))
                        .child(tr("recap_takeover.cta"))
                        .child(
                            svg()
                                .path(crate::assets::icon("arrow-right"))
                                .size(px(15. * scale))
                                .text_color(black(1.0)),
                        )
                        .on_click(cx.listener(|t, _, _, cx| t.see_recap(cx))),
                    )
                    .child(
                        crate::components::focus::keyboard_button(
                            div()
                                .id("recap-takeover-later")
                                .track_focus(&self.buttons[1]),
                        )
                        .h(px(48. * scale))
                        .px(px(6. * scale))
                        .rounded(px(8. * scale))
                        .border_2()
                        .border_color(later_ring)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(px(16. * scale))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(BODY_COLOR))
                        .hover(|s| s.text_color(white(1.0)))
                        .child(tr("recap_takeover.later"))
                        .on_click(cx.listener(|t, _, _, cx| t.close(cx))),
                    ),
            )
            .child(
                crate::components::focus::keyboard_button(
                    div()
                        .id("recap-takeover-close")
                        .track_focus(&self.buttons[2]),
                )
                .absolute()
                .left(px(CLOSE.0 * scale))
                .top(px(CLOSE.1 * scale))
                .size(px(CLOSE.2 * scale))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8. * scale))
                .border_1()
                .when(close_focused, |d| d.border_2())
                .border_color(close_border)
                .hover(|s| s.border_color(hex(0x8e919b)))
                .bg(black(0.45))
                .cursor_pointer()
                .child(
                    svg()
                        .path(crate::assets::icon("x"))
                        .size(px(18. * scale))
                        .text_color(white(1.0)),
                )
                .on_click(cx.listener(|t, _, _, cx| t.close(cx))),
            );

        crate::overlay::block_presses(div().id("recap-takeover"))
            .size_full()
            .key_context("RecapTakeover")
            .track_focus(&self.focus)
            .on_action(cx.listener(|t, _: &CloseRecapTakeover, _, cx| t.close(cx)))
            .on_action(cx.listener(|t, _: &FocusNext, window, cx| t.cycle(true, window, cx)))
            .on_action(cx.listener(|t, _: &FocusPrevious, window, cx| t.cycle(false, window, cx)))
            .opacity(opacity)
            .bg(black(1.0))
            .font_family(theme::FONT)
            .flex()
            .items_center()
            .justify_center()
            .child(stage)
            .into_any_element()
    }
}
