//! The Hydra Cloud modal, opened with the feature that asked for it ([`show`]).
//!
//! The overlay (rgba(0,0,0,.7), fading in over 0.2s and out over 0.25s), the
//! 1536:836 frame with its shadow and the close button are drawn here. The
//! remote promo page shows in that frame. On Windows the page is a webview in
//! a popup over the frame (hydra_cloud_page.rs); while the overlay fades the
//! frame shows the page's last capture, and the live page shows at full
//! opacity. On Linux it is a child webview over the frame on X11, a centered
//! window of its own on Wayland (hydra_cloud_page_linux.rs, no capture). On
//! macOS, or when the page can't be made, the frame shows the fallback: the
//! feature text and Learn more (the checkout page).

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, BoxShadow, Context, Entity, FocusHandle, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MotionDurationExt, MouseButton, ParentElement,
    Render, RenderImage, StatefulInteractiveElement, Styled, Subscription, Window, div, img,
    millis, prelude::FluentBuilder, px, svg,
};

use crate::app::tr;
use crate::assets::icon;
use crate::components::{ButtonTheme, button};
use crate::services::checkout::{CheckoutOptions, open_checkout};
use crate::theme::{self, black, ease, hex, white};

/// The remote page's design size.
const DESIGN_WIDTH: f32 = 1536.0;
const DESIGN_HEIGHT: f32 = 836.0;

/// The fade in (0.2s ease) and out (0.25s ease).
const OPEN: Duration = Duration::from_millis(200);
const CLOSE: Duration = Duration::from_millis(250);

/// Page captures kept for the fade-in (one per card layout and size).
#[cfg(any(windows, target_os = "linux"))]
const SHOTS_KEPT: usize = 2;

#[derive(Default)]
struct State {
    feature: String,
    open: bool,
    /// The fade-in started (open) or the fade-out started (closing).
    since: Option<Instant>,
    /// The overlay's opacity when the fade-out started.
    closing_from: f32,
    closing: bool,
    /// Bumped per open and close, so stale timers do nothing.
    generation: u64,
    /// The page can't be shown: the frame shows the fallback.
    unavailable: bool,
    /// The page's capture the frame shows while the live page is hidden.
    shot: Option<Arc<RenderImage>>,
    /// Captures of the page, newest last: (key, image).
    #[cfg(any(windows, target_os = "linux"))]
    shots: Vec<(String, Arc<RenderImage>)>,
    /// The frame's logical size at the last render (the capture key).
    frame_size: (f32, f32),
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

pub struct HydraCloud {
    focus: FocusHandle,
    /// The main window's moves (the page's popup follows them).
    _bounds: Option<Subscription>,
}

struct HydraCloudGlobal(Entity<HydraCloud>);

impl Global for HydraCloudGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| HydraCloud {
        focus: cx.focus_handle(),
        _bounds: None,
    });
    cx.set_global(HydraCloudGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<HydraCloud>> {
    cx.try_global::<HydraCloudGlobal>().map(|g| g.0.clone())
}

/// The UI language without its region (`pt` for `pt-BR`), else "en".
fn page_language() -> String {
    hydra_core::checkout::page_language(crate::app::i18n().language())
}

/// The card layout the page shows for a feature (the page's aliases; any
/// other key, "vikingfile" included, shows the achievements card).
#[cfg(any(windows, target_os = "linux"))]
fn page_card(feature: &str) -> &'static str {
    match feature {
        "backup" | "cloud-saving" | "saving" => "saving",
        "customization"
        | "profile-customization"
        | "banner"
        | "assets"
        | "custom-assets"
        | "game-assets"
        | "personalization" => "customization",
        "support" | "priority-support" => "support",
        _ => "achievements",
    }
}

/// What a capture of the page depends on: language, card and frame size.
#[cfg(any(windows, target_os = "linux"))]
fn shot_key(s: &State) -> String {
    format!(
        "{}:{}:{}x{}",
        page_language(),
        page_card(&s.feature),
        s.frame_size.0.round(),
        s.frame_size.1.round()
    )
}

/// The scripts the page gets at document start: the close button, Escape and
/// the subscribe relay (the page's webview on Windows and Linux).
pub(crate) fn page_init_script() -> String {
    // the x icon at size 20 (octicons draws it with the 16px glyph)
    const X_PATH: &str = "M3.72 3.72a.75.75 0 0 1 1.06 0L8 6.94l3.22-3.22a.749.749 0 0 1 1.275.326.749.749 0 0 1-.215.734L9.06 8l3.22 3.22a.749.749 0 0 1-.326 1.275.749.749 0 0 1-.734-.215L8 9.06l-3.22 3.22a.751.751 0 0 1-1.042-.018.751.751 0 0 1-.018-1.042L6.94 8 3.72 4.78a.75.75 0 0 1 0-1.06Z";
    format!(
        r#"(() => {{
  if (window.top !== window || window.__hydraCloud) return;
  const post = (message) => window.ipc.postMessage(message);
  const host = document.createElement("hydra-cloud-close");
  const shadow = host.attachShadow({{ mode: "closed" }});
  shadow.innerHTML = `<style>
    :host {{ all: initial; position: fixed; top: 16px; right: 16px; z-index: 2147483647; }}
    button {{ box-sizing: border-box; display: flex; align-items: center; justify-content: center;
      width: 36px; height: 36px; padding: 0; margin: 0; border: 1px solid rgba(255, 255, 255, 0.12);
      border-radius: 999px; background-color: rgba(255, 255, 255, 0.12); color: #fff;
      cursor: pointer; outline: none; transition: background-color 0.2s ease; }}
    button:hover {{ background-color: rgba(255, 255, 255, 0.24); }}
    svg {{ display: inline-block; overflow: visible; vertical-align: text-bottom; }}
  </style><button type="button" aria-label="Close"><svg aria-hidden="true" focusable="false"
    viewBox="0 0 16 16" width="20" height="20" fill="currentColor"><path d="{X_PATH}"></path></svg></button>`;
  shadow.querySelector("button").addEventListener("click", () => post("close"));
  // the document has no root element yet when this runs
  const mount = () => {{
    const root = document.documentElement;
    if (root && !host.isConnected) root.appendChild(host);
  }};
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", mount);
  else mount();
  window.addEventListener("message", (event) => {{
    const data = event.data;
    if (event.source === window && data && data.source === "hydra-cloud" && data.type === "subscribe") post("subscribe");
  }});
  window.addEventListener("keydown", (event) => {{
    if (event.key === "Escape") post("close");
  }}, true);
  let pageWidth = 0;
  const applyZoom = () => {{
    if (pageWidth > 0) host.style.zoom = String(window.innerWidth / pageWidth);
  }};
  window.addEventListener("resize", applyZoom);
  window.__hydraCloud = {{
    zoom(width) {{
      pageWidth = width;
      applyZoom();
      mount();
    }},
  }};
}})();"#
    )
}

/// Open the modal for `feature`: "achievements", "backup",
/// "achievements-points", "customization" or "vikingfile".
pub fn show(feature: &str) {
    let feature = feature.to_string();
    crate::ui_thread::invoke(move |cx| show_now(feature, cx));
}

fn show_now(feature: String, cx: &mut App) {
    let opening = with(|s| {
        s.feature = feature;
        // opened while closing: it opens again
        if s.open {
            return None;
        }
        s.open = true;
        s.closing = false;
        s.since = Some(Instant::now());
        s.generation += 1;
        Some(s.generation)
    });
    let Some(generation) = opening else {
        sync_page();
        return;
    };
    let base = hydra_core::config::checkout_url();
    let page = hydra_core::checkout::cloud_page_url(&base).and_then(|url| {
        let feature = with(|s| s.feature.clone());
        Some((
            hydra_core::checkout::cloud_page_src(
                &base,
                &page_language(),
                &feature,
                crate::services::analytics::enabled(&crate::services::prefs::get()),
            )?,
            url.origin().ascii_serialization(),
        ))
    });
    // no page address, or no page on this platform: the fallback
    let available = cfg!(any(windows, target_os = "linux")) && page.is_some();
    with(|s| s.unavailable = !available);
    cx.refresh_windows();
    #[cfg(any(windows, target_os = "linux"))]
    if let Some((src, origin)) = page.filter(|_| available) {
        // the feature and language to the page, then the page's last
        // capture for this card layout fades in with the overlay
        sync_page();
        with(|s| {
            let key = shot_key(s);
            s.shot = s
                .shots
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, image)| image.clone());
        });
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(OPEN + Duration::from_millis(20))
                .await;
            let _ = cx.update(|cx| {
                if !with(|s| s.open && s.generation == generation) {
                    return;
                }
                if !crate::hydra_cloud_page::exists() {
                    crate::hydra_cloud_page::create(src, origin, on_page_failed, cx);
                } else if crate::hydra_cloud_page::loaded() {
                    crate::hydra_cloud_page::show();
                }
            });
        })
        .detach();
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = (page, generation);
}

/// Send the page the feature and language now.
fn sync_page() {
    #[cfg(any(windows, target_os = "linux"))]
    {
        let feature = with(|s| s.feature.clone());
        crate::hydra_cloud_page::sync(&page_language(), &feature);
    }
}

/// The usage data switch changed: a page that is kept was made with the other
/// choice in its address. The next open makes it again.
pub fn usage_data_changed(cx: &mut App) {
    #[cfg(any(windows, target_os = "linux"))]
    crate::hydra_cloud_page::reset(cx);
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = cx;
}

/// The page couldn't be made: the frame's fallback.
#[cfg(any(windows, target_os = "linux"))]
fn on_page_failed(cx: &mut App) {
    with(|s| {
        if s.open {
            s.unavailable = true;
        }
    });
    cx.refresh_windows();
}

/// The page loaded: the language and feature, then the live page if the
/// modal is up.
#[cfg(any(windows, target_os = "linux"))]
pub fn on_page_loaded(cx: &mut App) {
    sync_page();
    if with(|s| s.open) {
        crate::hydra_cloud_page::show();
    }
    cx.refresh_windows();
}

/// The page's `subscribe` message: the checkout page, then close.
#[cfg(any(windows, target_os = "linux"))]
pub fn on_subscribe() {
    if with(|s| s.open) {
        crate::services::analytics::pressed("cloud_checkout");
        open_checkout(CheckoutOptions::default());
        close();
    }
}

/// The modal is up (or fading out).
pub fn is_open() -> bool {
    with(|s| s.open || s.closing)
}

/// Close: the 0.25s fade-out, then hidden (the page stays loaded).
pub fn close() {
    let now = Instant::now();
    let generation = with(|s| {
        if !s.open {
            return None;
        }
        s.closing_from = opacity(s, now);
        s.open = false;
        s.closing = true;
        s.since = Some(now);
        s.generation += 1;
        Some(s.generation)
    });
    let Some(generation) = generation else { return };
    #[cfg(any(windows, target_os = "linux"))]
    {
        // the page as it is now fades out in the frame
        match crate::hydra_cloud_page::capture() {
            Some(shot) => {
                with(|s| {
                    let key = shot_key(s);
                    s.shot = Some(shot.clone());
                    s.shots.retain(|(k, _)| *k != key);
                    s.shots.push((key, shot));
                    while s.shots.len() > SHOTS_KEPT {
                        s.shots.remove(0);
                    }
                });
                // the live page goes once the capture is drawn under it
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(34));
                    crate::ui_thread::invoke(move |cx| {
                        if with(|s| s.generation == generation) {
                            crate::hydra_cloud_page::hide(cx);
                        }
                    });
                });
            }
            None => crate::ui_thread::invoke(crate::hydra_cloud_page::hide),
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = generation;
    crate::ui_thread::invoke(|cx| cx.refresh_windows());
}

/// The main window hides to the tray: the page goes with it at once.
pub fn on_main_hidden(cx: &mut App) {
    #[cfg(any(windows, target_os = "linux"))]
    crate::hydra_cloud_page::hide(cx);
    let _ = cx;
    close();
}

/// The overlay's opacity now.
fn opacity(s: &State, now: Instant) -> f32 {
    let Some(since) = s.since else {
        return if s.open { 1.0 } else { 0.0 };
    };
    let elapsed = now.saturating_duration_since(since).as_secs_f32();
    if s.open {
        theme::ease((elapsed / OPEN.as_secs_f32()).min(1.0))
    } else if s.closing {
        s.closing_from * (1.0 - theme::ease((elapsed / CLOSE.as_secs_f32()).min(1.0)))
    } else {
        0.0
    }
}

/// __frame for a window of `width` x `height`: min(96vw, 94vh * 1536 / 836,
/// 1536px), shrunk to the overlay's 24px padding, centered.
fn frame_for(width: f32, height: f32) -> (f32, f32, f32, f32) {
    let w = (width * 0.96)
        .min(height * 0.94 * DESIGN_WIDTH / DESIGN_HEIGHT)
        .min(DESIGN_WIDTH)
        .min(width - 48.0)
        .max(0.0);
    let h = w * DESIGN_HEIGHT / DESIGN_WIDTH;
    ((width - w) / 2.0, (height - h) / 2.0, w, h)
}

/// __close: a 36px circle 16px from the top right, its fill .12 (.24 on
/// hover, 0.2s ease), the x icon at 20 in white. The live page draws its
/// own.
fn close_button(visible: bool) -> AnyElement {
    div()
        .when(!visible, |d| d.opacity(0.))
        .id("hydra-cloud-close")
        .absolute()
        .top(px(16.))
        .right(px(16.))
        .size(px(36.))
        .rounded_full()
        .border_1()
        .border_color(white(0.12))
        .bg(white(0.12))
        .transitions(|t| t.bg(millis(200).with_easing(ease)))
        .hover(|s| s.bg(white(0.24)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .on_click(|_, _, _| close())
        .child(
            svg()
                .path(icon("x-16"))
                .size(px(20.))
                .text_color(hex(0xffffff)),
        )
        .into_any_element()
}

/// __fallback: column, centered, gap 16px, padding 32px, muted text.
fn fallback() -> AnyElement {
    div()
        .size_full()
        .p(px(32.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(16.))
        .child(
            div()
                .text_center()
                .text_size(px(theme::BODY_SIZE))
                .text_color(hex(theme::MUTED))
                .child(tr("hydra_cloud.hydra_cloud_feature_found")),
        )
        .child(
            button("hydra-cloud-learn-more", ButtonTheme::Primary)
                .label(tr("hydra_cloud.learn_more"))
                .on_click(|_, _, _| {
                    open_checkout(CheckoutOptions::default());
                    close();
                }),
        )
        .into_any_element()
}

impl Render for HydraCloud {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let (alpha, shown, animating, unavailable, shot) = with(|s| {
            let alpha = opacity(s, now);
            let done = s.since.is_none_or(|since| {
                now.saturating_duration_since(since) >= if s.open { OPEN } else { CLOSE }
            });
            if s.closing && done {
                s.closing = false;
                s.since = None;
                // the modal is gone: the next open starts from its own capture
                s.shot = None;
                s.unavailable = false;
            }
            (
                alpha,
                s.open || s.closing,
                !done,
                s.unavailable,
                s.shot.clone(),
            )
        });
        if !shown {
            return div().into_any_element();
        }
        if animating {
            window.request_animation_frame();
        }
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let viewport = window.viewport_size();
        let (x, y, w, h) = frame_for(f32::from(viewport.width), f32::from(viewport.height));
        with(|s| s.frame_size = (w, h));
        #[cfg(any(windows, target_os = "linux"))]
        {
            // the page's popup follows the frame, and the window's moves
            crate::hydra_cloud_page::set_frame((x, y, w, h), window);
            if self._bounds.is_none() {
                self._bounds = Some(cx.observe_window_bounds(window, |_, _, _| {
                    crate::hydra_cloud_page::main_moved()
                }));
            }
        }
        let native_x = shot.is_none() || unavailable;
        let content = if unavailable {
            fallback()
        } else {
            // the page's capture while the live page is hidden; #080808
            // while it loads
            div()
                .size_full()
                .children(shot.map(|shot| img(shot).size_full().rounded(px(12.))))
                .into_any_element()
        };
        let frame = div()
            .id("hydra-cloud-frame")
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .rounded(px(12.))
            // box-shadow: 0 24px 64px rgba(0, 0, 0, 0.55)
            .shadow(vec![
                BoxShadow::new(px(0.), px(24.), black(0.55)).blur_radius(px(64.)),
            ])
            // the page's and the fallback's background
            .bg(hex(0x080808))
            .overflow_hidden()
            // presses on the frame never reach the overlay
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(content)
            .child(close_button(native_x));
        div()
            .id("hydra-cloud-overlay")
            .size_full()
            .opacity(alpha)
            .bg(black(0.7))
            // __overlay: blur(2px) over the page, fading with the overlay
            .backdrop_blur(px(2.0 * alpha))
            .map(crate::overlay::block_presses)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    close();
                    cx.stop_propagation();
                }
            }))
            // a press on the overlay itself (not the frame) closes it
            .on_mouse_down(MouseButton::Left, |_, _, _| close())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(frame)
            .into_any_element()
    }
}
