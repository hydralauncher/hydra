//! The cloud gift modal, opened from the notifications page. It also opens
//! on its own: on every notification sync (startup included) it looks for a
//! pending gift in the latest notifications.
//!
//! The reveal (2.912s) runs from one clock on spring curves: the rays turn
//! and grow, the logo grows, both rise 120px, then the panel opens. The logo
//! is logo-figma.svg rasterized with its color filter; its shine (a blurred
//! gradient bar masked by the logo, screen blended) is painted on a worker
//! while it sweeps. The rays, the logo and the short-window stage scale are
//! element transforms.
//!
//! Testing without touching real gifts: `HYDRA_CLOUD_GIFT_MOCK=1` (or
//! `long`, `none` for the message variants) replaces the notification list
//! and the gift with a mocked pending gift, so the modal opens at startup;
//! Accept then sends nothing (`HYDRA_CLOUD_GIFT_MOCK_ACCEPT_MS=<ms>` holds
//! the mocked accept that long).

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, BoxShadow, Context, ElementTransform, Entity, FocusHandle,
    FontWeight, Global, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    RenderImage, SharedString, StatefulInteractiveElement, Styled, Window, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, svg,
};
use hydra_core::api::Options;
use hydra_core::checkout::{self, CheckoutOptions, CloudGift as Gift};
use serde_json::{Value, json};

use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::{ButtonTheme, button};
use crate::theme::{self, Tween, black, hex, reduced_motion, white};
use crate::ui_thread;

static LOGO_SVG: &[u8] = include_bytes!("../../../assets/cloud-gift/logo-figma.svg");
static LOGO_VECTOR: &[u8] = include_bytes!("../../../assets/cloud-gift/logo-vector.png");
static LOGO_STROKE: &[u8] = include_bytes!("../../../assets/cloud-gift/logo-stroke.png");
static RAYS_OUTER: &[u8] = include_bytes!("../../../assets/cloud-gift/rays-outer.png");
static RAYS_INNER: &[u8] = include_bytes!("../../../assets/cloud-gift/rays-inner.png");

/// The overlay's fade in and out (opacity over 0.2s).
const FADE_MS: f32 = 200.0;
/// The reveal's length: the panel's animation ends here.
const REVEAL: f32 = 2.912;
/// The logo box (CSS px).
const LOGO: f32 = 352.0;
/// The message card's text box: the 544px panel less its borders, the
/// panel's 16px, the body's 24px and the card's 28px padding on each side.
const MESSAGE_WIDTH: f32 = 544.0 - 2.0 - 32.0 - 48.0 - 56.0;

#[derive(Default)]
struct State {
    /// a search for a pending gift is running
    checking: bool,
    /// gifts dismissed this session
    dismissed: HashSet<String>,
    /// a notification click is fetching this gift
    active: Option<String>,
    /// the notification shown (or being opened)
    notification: Option<Value>,
    gift: Option<Gift>,
    accepting: bool,
    /// The modal's art, kept while it is on screen.
    art: Option<Arc<Art>>,
    /// Bumped per shown gift and per hide: stale loads and shine frames are
    /// dropped, and the shine worker stops.
    generation: Arc<AtomicU64>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// HYDRA_CLOUD_GIFT_MOCK: "1"/"short", "long", "markup" (HTML the sanitizer
/// cuts down) or "none" (no message).
fn mock() -> Option<String> {
    std::env::var("HYDRA_CLOUD_GIFT_MOCK")
        .ok()
        .filter(|v| !v.is_empty() && v != "0")
}

const MOCK_GIFT_ID: &str = "M0ckG1ft";

fn mock_notification() -> Value {
    json!({
        "id": "mock-cloud-gift",
        "type": checkout::GIFT_NOTIFICATION,
        "isRead": false,
        "variables": {
            "giftId": MOCK_GIFT_ID,
            "durationMonths": "3",
            "buyerDisplayName": "Hydra Tester",
        },
        "createdAt": "2026-11-08T12:00:00.000Z",
    })
}

fn mock_gift(variant: &str) -> Gift {
    let message = match variant {
        "none" => None,
        "long" => Some(
            "<p>Happy birthday! I hope this keeps your saves safe on every machine you \
             play on. Thanks for all the late-night co-op sessions this year, and for \
             always waiting while I figured out the controls. Here is to many more \
             achievements together, and to finally finishing that 100% run we keep \
             promising each other. Enjoy the cloud, and see you online soon!</p>"
                .to_string(),
        ),
        // what the sanitizer cuts: the link and image keep only their text,
        // the script goes, <div> and <del> are unwrapped, the marks go
        "markup" => Some(
            "<p>Enjoy <b>the cloud</b>, <s>no strings</s> <del>del</del> \
             <a href=\"https://example.com\">a link</a><img src=\"x\">.\
             <script>alert(1)</script></p><div>Z&#x301;a&#x308;lgo</div>"
                .to_string(),
        ),
        // the short one with marks (the card renders the sanitized HTML)
        _ => Some("<p>Enjoy <b>the cloud</b>! See you <i>online</i>.</p>".to_string()),
    };
    Gift {
        id: MOCK_GIFT_ID.into(),
        duration_months: 3,
        message,
        status: checkout::GIFT_PENDING.into(),
        buyer_id: "Te5tUser".into(),
        buyer_name: "Hydra Tester".into(),
        buyer_picture: None,
    }
}

// ---- the overlay ------------------------------------------------------------

/// What the modal shows, set when it opens.
struct Shown {
    title: SharedString,
    /// The message as the card shows it (empty: no card) and its marks.
    message: SharedString,
    message_runs: Runs,
    /// 20px inside a <p>, else the card's 14px * 1.35
    line_height: f32,
    buyer_name: SharedString,
    avatar: Option<Arc<RenderImage>>,
    art: Arc<Art>,
    /// The logo as drawn now (the shine replaces it while it sweeps).
    logo: Arc<RenderImage>,
    /// The timeline's clock.
    opened: Instant,
}

pub struct CloudGiftOverlay {
    focus: FocusHandle,
    shown: Option<Shown>,
    /// The overlay's opacity (0.2s in and out).
    fade: Tween,
    closing: bool,
    reduced_motion: bool,
    later_hover: bool,
    buyer_hover: bool,
    /// Shine frames replaced on screen, dropped from the atlas next frame.
    retired: Vec<Arc<RenderImage>>,
    /// The message card's scroll (Big Picture scrolls it from the pad).
    message_scroll: gpui::ScrollHandle,
    /// The reveal ended (Big Picture's items become focusable).
    revealed: bool,
}

struct GiftGlobal(Entity<CloudGiftOverlay>);

impl Global for GiftGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| CloudGiftOverlay {
        focus: cx.focus_handle(),
        shown: None,
        fade: Tween::new(0.0, FADE_MS, theme::ease),
        closing: false,
        reduced_motion: reduced_motion(),
        later_hover: false,
        buyer_hover: false,
        retired: Vec::new(),
        message_scroll: gpui::ScrollHandle::new(),
        revealed: false,
    });
    cx.set_global(GiftGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<CloudGiftOverlay>> {
    cx.try_global::<GiftGlobal>().map(|g| g.0.clone())
}

fn update(cx: &mut App, f: impl FnOnce(&mut CloudGiftOverlay, &mut Context<CloudGiftOverlay>)) {
    if let Some(entity) = entity(cx) {
        entity.update(cx, |o, cx| {
            f(o, cx);
            cx.notify();
        });
    }
}

// ---- finding and opening gifts ------------------------------------------

/// The newest notifications (filter all, take 20), the first
/// CLOUD_GIFT_RECEIVED whose gift is still PENDING_ACCEPTANCE and not
/// dismissed or suppressed. On every notification sync.
pub fn find_pending(cx: &mut App) {
    let busy = with(|s| s.checking || s.notification.is_some());
    if busy || !app::api().is_logged_in() {
        return;
    }
    if let Some(variant) = mock() {
        let id = MOCK_GIFT_ID.to_string();
        if with(|s| s.dismissed.contains(&id)) {
            return;
        }
        with(|s| s.notification = Some(mock_notification()));
        present(mock_gift(&variant), cx);
        return;
    }
    let api = app::api();
    with(|s| s.checking = true);
    ui_thread::spawn(
        "cloud-gift-check",
        move || {
            api.get(
                "/profile/notifications",
                &[
                    ("filter", "all".into()),
                    ("take", "20".into()),
                    ("skip", "0".into()),
                ],
                Options::default(),
            )
        },
        |response, cx| match response {
            Ok(response) => check_candidates(response, cx),
            Err(error) => {
                log::error!("Failed to check Cloud Gift notifications: {error}");
                with(|s| s.checking = false);
            }
        },
    );
}

/// The gift notifications that may still be shown, then their details one by
/// one until a pending gift turns up.
fn check_candidates(response: Value, _cx: &mut App) {
    let db = app::db();
    let candidates: Vec<(String, Value)> = response
        .get("notifications")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|n| checkout::gift_id_of(n).map(|id| (id, n.clone())))
                .filter(|(id, _)| !with(|s| s.dismissed.contains(id)))
                // suppressed in LevelDB (a value other than null or false)
                .filter(|(id, _)| {
                    !db.get::<Value>(&checkout::suppression_key(id))
                        .is_some_and(|v| !v.is_null() && v != Value::Bool(false))
                })
                .collect()
        })
        .unwrap_or_default();
    if candidates.is_empty() {
        with(|s| s.checking = false);
        return;
    }
    let api = app::api();
    ui_thread::spawn(
        "cloud-gift-details",
        move || {
            for (id, notification) in candidates {
                let details = api
                    .get(&format!("/cloud-gifts/{id}"), &[], Options::default())
                    .ok()
                    .and_then(|v| Gift::from_json(&id, &v));
                if let Some(gift) = details.filter(Gift::is_pending) {
                    return Some((notification, gift));
                }
            }
            None
        },
        |found, cx| {
            with(|s| s.checking = false);
            let Some((notification, gift)) = found else {
                return;
            };
            let free = with(|s| {
                s.active.is_none() && s.notification.is_none() && !s.dismissed.contains(&gift.id)
            });
            if free {
                with(|s| s.notification = Some(notification));
                present(gift, cx);
            }
        },
    );
}

/// The notifications page's click on a gift. A gift that is no longer
/// pending opens its checkout page instead.
pub fn open_from_notification(notification: &Value, cx: &mut App) {
    let Some(id) = checkout::gift_id_of(notification) else {
        return;
    };
    with(|s| {
        s.active = Some(id.clone());
        s.gift = None;
        s.notification = Some(notification.clone());
    });
    hide_now(cx);
    if let Some(variant) = mock() {
        present(mock_gift(&variant), cx);
        return;
    }
    let api = app::api();
    let wanted = id.clone();
    ui_thread::spawn(
        "cloud-gift-open",
        move || api.get(&format!("/cloud-gifts/{id}"), &[], Options::default()),
        move |details, cx| {
            if with(|s| s.active.as_deref() != Some(wanted.as_str())) {
                return;
            }
            match details
                .map_err(|e| e.to_string())
                .and_then(|v| Gift::from_json(&wanted, &v).ok_or_else(|| "bad gift".to_string()))
            {
                Ok(gift) if gift.is_pending() => present(gift, cx),
                Ok(_) => {
                    with(|s| {
                        s.active = None;
                        s.notification = None;
                    });
                    crate::services::checkout::open_checkout(CheckoutOptions::gift_page(&wanted));
                }
                Err(error) => {
                    log::error!("Failed to open Cloud Gift modal: {error}");
                    with(|s| {
                        s.active = None;
                        s.notification = None;
                    });
                }
            }
        },
    );
}

/// Fill the modal, then show it once its art is ready (the logo is
/// rasterized on a worker).
fn present(gift: Gift, cx: &mut App) {
    let generation = with(|s| {
        s.gift = Some(gift.clone());
        s.accepting = false;
        s.generation.fetch_add(1, Ordering::SeqCst) + 1
    });
    let scale = app::scale();
    let reuse = with(|s| s.art.clone().filter(|a| (a.scale - scale).abs() < 0.01));
    let tracked = with(|s| s.generation.clone());
    let finish = move |art: Arc<Art>, cx: &mut App| {
        if tracked.load(Ordering::SeqCst) != generation {
            return;
        }
        show(gift, art, generation, cx);
    };
    match reuse {
        Some(art) => finish(art, cx),
        None => ui_thread::spawn_local(
            cx,
            move || Art::render(scale),
            move |art, cx| match art {
                Some(art) => finish(Arc::new(art), cx),
                None => log::error!("cloud gift: could not render the logo"),
            },
        ),
    }
}

fn show(gift: Gift, art: Arc<Art>, generation: u64, cx: &mut App) {
    with(|s| s.art = Some(art.clone()));
    let title = app::i18n()
        .t_count(
            "notifications_page.cloud_gift_received_title",
            gift.duration_months as f64,
            &[],
        )
        .into();
    let raw = gift.message.clone().unwrap_or_default();
    let (message, message_runs) = message_rich(&raw);
    // the card renders the sanitized HTML: a <p> that survives sets its line
    let html = hydra_core::html_sanitizer::sanitize_html(&raw);
    let shown = Shown {
        title,
        message: message.into(),
        message_runs,
        line_height: if html.contains("<p") { 20.0 } else { 18.9 },
        buyer_name: gift.buyer_name.clone().into(),
        avatar: None,
        logo: art.logo.clone(),
        art,
        opened: Instant::now(),
    };
    update(cx, |o, _| {
        o.shown = Some(shown);
        o.closing = false;
        o.later_hover = false;
        o.buyer_hover = false;
        let now = Instant::now();
        o.fade = Tween::new(
            0.0,
            if o.reduced_motion { 0.0 } else { FADE_MS },
            theme::ease,
        );
        o.fade.set(1.0, now);
    });
    if let Some(url) = gift.buyer_picture.clone() {
        let tracked = with(|s| s.generation.clone());
        crate::images::load_max_width(
            url,
            (38.0 * app::scale()).ceil() as u32,
            move |image, cx| {
                if tracked.load(Ordering::SeqCst) == generation {
                    update(cx, |o, _| {
                        if let Some(shown) = o.shown.as_mut() {
                            shown.avatar = Some(image);
                        }
                    });
                }
            },
        );
    }
    // the shine, from the end of the reveal (cloud-gift-logo-shine 10s
    // ease-out 5s infinite)
    if !reduced_motion() {
        start_shine(generation, cx);
    }
}

/// Hide the gift for this session; every window hears it.
fn dismiss_current(cx: &mut App) {
    let id = with(|s| {
        s.active = None;
        s.notification.as_ref().and_then(checkout::gift_id_of)
    });
    if let Some(id) = &id {
        with(|s| s.dismissed.insert(id.clone()));
    }
    with(|s| {
        s.notification = None;
        s.gift = None;
    });
    hide(cx);
    // the effect re-runs: another pending gift may be next
    find_pending(cx);
}

/// Accept: POST /cloud-gifts/:id/accept, then dismiss, refresh the user and
/// open the gift's checkout page.
fn accept(cx: &mut App) {
    let Some(id) = with(|s| {
        (!s.accepting)
            .then(|| s.notification.as_ref().and_then(checkout::gift_id_of))
            .flatten()
    }) else {
        return;
    };
    with(|s| s.accepting = true);
    cx.refresh_windows();
    if mock().is_some() {
        eprintln!("cloud gift mock: accept {id} (nothing sent, no checkout opened)");
        // HYDRA_CLOUD_GIFT_MOCK_ACCEPT_MS: the mocked request takes that long
        // (Accept's spinner shows meanwhile)
        let wait = std::env::var("HYDRA_CLOUD_GIFT_MOCK_ACCEPT_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        if wait == 0 {
            finish_accept(&id, Ok(()), false, cx);
        } else {
            ui_thread::spawn(
                "cloud-gift-mock-accept",
                move || {
                    std::thread::sleep(Duration::from_millis(wait));
                    Ok::<(), String>(())
                },
                move |result, cx| finish_accept(&id, result, false, cx),
            );
        }
        return;
    }
    let api = app::api();
    let posted = id.clone();
    ui_thread::spawn(
        "cloud-gift-accept",
        move || {
            api.post(
                &format!("/cloud-gifts/{posted}/accept"),
                &json!({}),
                Options::default(),
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        },
        move |result, cx| finish_accept(&id, result, true, cx),
    );
}

fn finish_accept(id: &str, result: Result<(), String>, real: bool, cx: &mut App) {
    match result {
        Ok(()) => {
            dismiss_current(cx);
            if real {
                // the user's details again
                app::reload_user(cx);
                crate::services::checkout::open_checkout(CheckoutOptions::gift_page(id));
            }
        }
        Err(error) => log::error!("Failed to accept Cloud Gift: {error}"),
    }
    with(|s| s.accepting = false);
    cx.refresh_windows();
}

/// The exit: fade out, then unmount and drop the art.
fn hide(cx: &mut App) {
    with(|s| s.generation.fetch_add(1, Ordering::SeqCst));
    update(cx, |o, _| {
        if o.shown.is_some() && !o.closing {
            o.closing = true;
            o.fade.set(0.0, Instant::now());
        }
    });
}

/// A new notification replaces the one up without an exit fade.
fn hide_now(cx: &mut App) {
    with(|s| s.generation.fetch_add(1, Ordering::SeqCst));
    update(cx, |o, _| {
        if let Some(shown) = o.shown.take() {
            o.retired.push(shown.logo);
        }
        o.closing = false;
    });
}

/// The buyer's name: dismiss the gift and open their profile
/// (`/big-picture/profile/..` in Big Picture's copy of the modal).
fn open_buyer(cx: &mut App) {
    let buyer = with(|s| s.gift.as_ref().map(|g| g.buyer_id.clone()));
    dismiss_current(cx);
    if let Some(id) = buyer.filter(|id| !id.is_empty()) {
        let path = format!("/profile/{id}");
        if !crate::big_picture::navigate(&path, cx) {
            crate::shell::navigate(path, cx);
        }
    }
}

/// Big Picture's copy of the modal: the same overlay drawn in its window while a gift is shown (whether one is), with the pad's
/// actions.
pub(crate) fn bp_shown(cx: &App) -> bool {
    entity(cx).is_some_and(|e| e.read(cx).shown.is_some())
}

/// The modal's Accept.
pub(crate) fn bp_accept(cx: &mut App) {
    accept(cx);
}

/// Decide later.
pub(crate) fn bp_decide_later(cx: &mut App) {
    dismiss_current(cx);
}

/// The buyer's profile link.
pub(crate) fn bp_open_buyer(cx: &mut App) {
    open_buyer(cx);
}

/// The reveal is complete: the modal's items are focusable.
pub(crate) fn bp_revealed(cx: &App) -> bool {
    entity(cx).is_some_and(|e| {
        let o = e.read(cx);
        o.shown.is_some() && o.revealed
    })
}

/// The modal has a message card (its focus item).
pub(crate) fn bp_has_message(cx: &App) -> bool {
    entity(cx).is_some_and(|e| {
        e.read(cx)
            .shown
            .as_ref()
            .is_some_and(|s| !s.message.is_empty())
    })
}

/// Scroll the focused message card 96px; false at its end (the focus moves
/// on instead).
pub(crate) fn bp_scroll_message(down: bool, cx: &mut App) -> bool {
    const STEP: f32 = 96.0;
    let Some(entity) = entity(cx) else {
        return false;
    };
    entity.update(cx, |o, cx| {
        let scroll = &o.message_scroll;
        let max = f32::from(scroll.max_offset().y);
        let top = -f32::from(scroll.offset().y);
        let next = if down {
            (top + STEP).min(max)
        } else {
            (top - STEP).max(0.0)
        };
        if max <= 0.0 || (next - top).abs() < 0.5 {
            return false;
        }
        scroll.set_offset(gpui::point(px(0.), px(-next)));
        cx.notify();
        true
    })
}

// ---- the timeline -----------------------------------------------------------

/// The firm, soft and logo spring curves.
mod springs {
    pub fn firm(p: f32) -> f32 {
        1.0 - (-p * 11.1803).exp() * ((p * 0.1581).cos() + 70.7054 * (p * 0.1581).sin())
    }
    pub fn soft(p: f32) -> f32 {
        1.0 - (-p * 7.6657).exp() * ((p * 6.7605).cos() + 1.1339 * (p * 6.7605).sin())
    }
    pub fn logo(p: f32) -> f32 {
        1.0 - (-p * 8.3046).exp() * ((p * 2.7296).cos() + 3.0424 * (p * 2.7296).sin())
    }
    /// Progress through the keyframe segment [from, to] (seconds).
    pub fn seg(t: f32, from: f32, to: f32) -> f32 {
        ((t - from) / (to - from)).clamp(0.0, 1.0)
    }
}

/// The timeline at `t` seconds (or its end state).
struct Frame {
    rise: f32,
    rotation: f32,
    outer_scale: f32,
    inner_scale: f32,
    logo_scale: f32,
    panel: f32,
}

fn frame_at(t: f32, running: bool) -> Frame {
    use springs::*;
    if !running {
        return Frame {
            rise: 1.0,
            rotation: 0.0,
            outer_scale: 1.0,
            inner_scale: 1.0,
            logo_scale: 1.0,
            panel: 1.0,
        };
    }
    // the rings' rotation and scale settle by 1.0104s; the rings and the
    // logo rise 120px between 1.008s and 1.7028s
    let ring = seg(t, 0.0, 1.0104);
    Frame {
        rise: firm(seg(t, 1.008, 1.7028)),
        rotation: -66.482 * (1.0 - firm(ring)),
        outer_scale: 0.546 + 0.454 * firm(ring),
        inner_scale: 0.546 + 0.454 * soft(ring),
        // the logo's scale: full size at 1.0104s
        logo_scale: 0.08 + 0.92 * logo(ring),
        // the panel's height and opacity from 1.4346s
        panel: firm(seg(t, 1.4346, REVEAL)),
    }
}

// ---- the shine ----------------------------------------------------------------

/// `animation: cloud-gift-logo-shine 10s ease-out 5s infinite both`, from
/// when the modal appeared. The reveal has ended by then (2.912s), so the
/// logo is at full size. Frames are painted on a worker: idle between
/// sweeps, ~60fps during the 1.2s each one lasts.
fn start_shine(generation: u64, cx: &mut App) {
    let Some(art) = with(|s| s.art.clone()) else {
        return;
    };
    let tracked = with(|s| s.generation.clone());
    let opened = Instant::now();
    let _ = cx;
    std::thread::spawn(move || {
        let bar = ShineBar::new();
        let frame = Duration::from_micros(16_667);
        let mut was_active = false;
        loop {
            if tracked.load(Ordering::SeqCst) != generation {
                return;
            }
            let elapsed = opened.elapsed().as_secs_f32();
            let tau = if elapsed >= 5.0 {
                (elapsed - 5.0) % 10.0
            } else {
                -1.0
            };
            let active = (0.0..1.25).contains(&tau);
            if active {
                let (opacity, shift) = shine_at(tau);
                let started = Instant::now();
                let image = art.shine_frame(opacity, shift, &bar);
                let tracked = tracked.clone();
                ui_thread::invoke(move |cx| {
                    if tracked.load(Ordering::SeqCst) == generation {
                        set_logo(image, cx);
                    }
                });
                was_active = true;
                std::thread::sleep(frame.saturating_sub(started.elapsed()));
                continue;
            }
            if was_active {
                // back to the plain logo between sweeps
                was_active = false;
                let image = art.logo.clone();
                let tracked = tracked.clone();
                ui_thread::invoke(move |cx| {
                    if tracked.load(Ordering::SeqCst) == generation {
                        set_logo(image, cx);
                    }
                });
            }
            // sleep until the next sweep (checking for a hide now and then)
            let wait = if tau < 0.0 { 5.0 - elapsed } else { 10.0 - tau };
            std::thread::sleep(Duration::from_secs_f32(wait.clamp(0.0, 0.25)));
        }
    });
}

fn set_logo(image: Arc<RenderImage>, cx: &mut App) {
    update(cx, |o, _| {
        let Some(shown) = o.shown.as_mut() else {
            return;
        };
        let old = std::mem::replace(&mut shown.logo, image);
        // the plain logo stays (it is the art's); painted frames go
        if !Arc::ptr_eq(&old, &shown.art.logo) {
            o.retired.push(old);
        }
    });
}

/// Lines `text` wraps into at `size`, `width` wide (newlines break too).
fn line_count(text: &str, size: f32, bold: bool, width: f32, window: &mut Window) -> usize {
    if text.is_empty() {
        return 0;
    }
    let mut font = gpui::font(theme::FONT);
    if bold {
        font.weight = FontWeight::BOLD;
    }
    let run = gpui::TextRun {
        len: text.len(),
        font,
        color: theme::hsla(hex(theme::MUTED)),
        background_color: None,
        underline: None,
        strikethrough: None,
        letter_spacing: None,
    };
    window
        .text_system()
        .shape_text(
            SharedString::from(text.to_string()),
            px(size),
            &[run],
            Some(px(width)),
            None,
        )
        .map(|s| s.line_count())
        .unwrap_or(1)
}

/// A __rays layer: the PNG (`size` px, centered on the stage point
/// `center`) drawn as `translateY(rise) scale(scale) rotate(degrees)`
/// around its center.
fn rays(
    image: &Arc<RenderImage>,
    size: f32,
    center: (f32, f32),
    rise: f32,
    scale: f32,
    degrees: f32,
) -> AnyElement {
    img(image.clone())
        .absolute()
        .left(px(center.0 - size / 2.0))
        .top(px(center.1 - size / 2.0))
        .size(px(size))
        .transform(
            ElementTransform::translate(px(0.), px(rise))
                .then_scale(scale)
                .then_rotate_degrees(degrees),
        )
        .into_any_element()
}

/// The avatar: 40px, 4px radius, 1px border, a person icon at 70%.
fn gift_avatar(image: Option<Arc<RenderImage>>) -> AnyElement {
    div()
        .size(px(40.))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::BACKGROUND))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match image {
            Some(image) => d.child(crate::components::cover::cover_rounded(image, 4.0)),
            None => d.child(
                svg()
                    .path(icon("person"))
                    .size(px(28.))
                    .text_color(hex(theme::MUTED)),
            ),
        })
        .into_any_element()
}

// ---- Big Picture's copy ----------------------------------------------------

pub(crate) const BP_ACCEPT: &str = "big-picture-cloud-gift-modal-accept";
pub(crate) const BP_BUYER: &str = "big-picture-cloud-gift-modal-buyer-profile";
pub(crate) const BP_LATER: &str = "big-picture-cloud-gift-modal-decide-later";
pub(crate) const BP_MESSAGE: &str = "big-picture-cloud-gift-modal-message";

/// `__sender.button` (a link Button): 4px padding, the 40px avatar (radius
/// 6px; the fallback a filled user icon on white .08), 8px gap, the name
/// 14px bold; hover / focus-visible white on a teal tint with a 1px outline
/// 2px out.
fn bp_sender(
    shown: &Shown,
    max_w: f32,
    active: bool,
    cx: &mut Context<CloudGiftOverlay>,
) -> AnyElement {
    let avatar = div()
        .size(px(40.))
        .flex_none()
        .rounded(px(6.))
        .overflow_hidden()
        .map(|d| match shown.avatar.clone() {
            Some(image) => d.child(crate::components::cover::cover_rounded(image, 6.0)),
            None => d
                .bg(white(0.08))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon("bp-user-fill-30"))
                        .size(px(24.))
                        .text_color(hex(theme::SUBTLE)),
                ),
        });
    div()
        .relative()
        .max_w(px(max_w))
        .child(
            div()
                .id("cloud-gift-sender")
                .p(px(4.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(8.))
                .when(active, |d| d.bg(gpui::rgba(0x1debe114)))
                .cursor_pointer()
                .on_hover(cx.listener(|o, hovered: &bool, _, cx| {
                    o.buyer_hover = *hovered;
                    cx.notify();
                }))
                .on_click(|_, _, cx| open_buyer(cx))
                .child(avatar)
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(14.))
                        .font_weight(FontWeight::BOLD)
                        .letter_spacing(px(0.14))
                        .text_color(hex(if active { 0xffffff } else { theme::BODY }))
                        .child(shown.buyer_name.clone()),
                ),
        )
        .when(active, |d| {
            d.child(crate::big_picture::components::outline(
                1.,
                2.,
                8.,
                gpui::rgba(0x1debe18c),
            ))
        })
        .into_any_element()
}

/// `__accept.button`: 40px, 10px 16px padding, white 13px semibold on
/// linear-gradient(91deg, #0cf1ca, #1dcceb) under a 20% black layer, a 1px
/// white .1 border, radius 8px; focus-visible brightness(1.12), a 1px
/// #1debe1 outline 3px out and a 16px glow; disabled at half opacity.
/// While accepting (`loading`): Big Picture's `Button` spinner on the left
/// (20px, a turn a second), its 1px rule at 20% 16px to its right, 32px
/// before the label.
fn bp_accept_button(disabled: bool, loading: bool, focused: bool) -> AnyElement {
    // the colours times .8 (the black layer), times 1.12 more when focused
    let (from, to) = if focused {
        (0x0bd8b5, 0x1ab7d3)
    } else {
        (0x0ac1a2, 0x17a3bc)
    };
    let button = div()
        .id("cloud-gift-accept")
        .h(px(40.))
        .px(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .border_1()
        .border_color(white(0.1))
        .bg(linear_gradient(
            91.,
            linear_color_stop(hex(from), 0.),
            linear_color_stop(hex(to), 1.),
        ))
        .when(focused, |d| {
            d.shadow(vec![
                BoxShadow::new(px(0.), px(0.), gpui::rgba(0x1debe14d)).blur_radius(px(16.)),
            ])
        })
        .text_size(px(13.))
        .line_height(px(16.59))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui::white())
        .when(!disabled, |d| {
            d.cursor_pointer().on_click(|_, _, cx| accept(cx))
        })
        .when(loading, |d| {
            // .button__loading-icon { animation: spin 1s linear infinite }
            let turn = ((crate::big_picture::motion::clock_ms() % 1000.) / 1000.) as f32;
            d.gap(px(32.)).child(
                div()
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(20.))
                    .h(px(18.))
                    .child(
                        div()
                            .flex_none()
                            .size(px(20.))
                            .transform(gpui::ElementTransform::rotate_degrees(turn * 360.))
                            .child(crate::big_picture::components::icon(
                                "spinner",
                                20.,
                                crate::big_picture::theme::white(1.),
                            )),
                    )
                    // .button__icon-container--left::after
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right(px(-16.))
                            .h_full()
                            .w(px(1.))
                            .bg(white(0.2)),
                    )
                    .child(
                        gpui::canvas(
                            |_, window, _| window.request_animation_frame(),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_0(),
                    ),
            )
        })
        .child(tr("notifications_page.cloud_gift_launcher_accept"));
    div()
        .relative()
        .when(disabled, |d| d.opacity(0.5))
        .child(button)
        .when(focused, |d| {
            d.child(crate::big_picture::components::outline(
                1.,
                3.,
                8.,
                gpui::rgba(0x1debe1ff),
            ))
        })
        .into_any_element()
}

impl Render for CloudGiftOverlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        let now = Instant::now();
        if self.closing && !self.fade.running(now) {
            // the exit ended: unmount, drop the art
            self.closing = false;
            // Big Picture drew its focus layer for the gift before this: draw
            // again without it, or it takes the next press
            window.on_next_frame(|window, _| window.refresh());
            if let Some(shown) = self.shown.take()
                && !Arc::ptr_eq(&shown.logo, &shown.art.logo)
            {
                let _ = window.drop_image(shown.logo);
            }
            if let Some(art) = with(|s| s.art.take())
                && let Ok(art) = Arc::try_unwrap(art)
            {
                for image in [art.logo, art.rays_outer, art.rays_inner] {
                    let _ = window.drop_image(image);
                }
            }
        }
        let Some(shown) = self.shown.as_ref() else {
            return div().into_any_element();
        };
        let alpha = self.fade.value(now);
        let t = now.duration_since(shown.opened).as_secs_f32();
        let running = !self.reduced_motion && t < REVEAL;
        let revealed = !running;
        if running || self.fade.running(now) {
            window.request_animation_frame();
        }
        if self.revealed != revealed {
            self.revealed = revealed;
            // Big Picture's items become focusable
            if let Some(root) = crate::big_picture::root() {
                cx.defer(move |cx| root.update(cx, |_, cx| cx.notify()));
            }
        }
        // Big Picture's copy: its own styles, the pad's focus (its navigation
        // layer) instead of the keyboard's
        let bp = crate::big_picture::window().is_some_and(|h| h == window.window_handle());
        let bp_focus = |id: &str| bp && crate::big_picture::nav::is_focus_visible(id);
        if !bp && !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let f = frame_at(t, running);
        let viewport = window.viewport_size();
        let (w, h) = (f32::from(viewport.width), f32::from(viewport.height));
        // __stage: transform scale(0.88) when the window is at most 680px
        // tall, around its center
        let k = if h <= 680.0 { 0.88 } else { 1.0 };
        let accepting = with(|s| s.accepting);

        let panel_w = (544.0f32).min(w - 48.0);
        let inner_w = panel_w - 2.0 - 32.0 - 48.0;
        let lines = line_count(
            &shown.message,
            14.0,
            false,
            MESSAGE_WIDTH.min(inner_w - 56.0),
            window,
        );
        // __message-card: 16px padding, the lines, the closing quote's line
        // (14px * 1.35), at most 226px tall
        let card_content = 16.0 + lines as f32 * shown.line_height + 18.9 + 16.0;
        let card_h = card_content.min(226.0);
        // the extra height: the message card past 88px, up to 140px
        let extra = if lines == 0 {
            0.0
        } else {
            (card_h - 88.0).clamp(0.0, 140.0)
        };
        let panel_h = 435.0 + extra;
        // __title: 20px (Big Picture: 21px), line-height 1.3
        let (title_size, title_lh) = if bp { (21.0, 27.3) } else { (20.0, 26.0) };
        let title_lines = line_count(&shown.title, title_size, true, panel_w - 82.0, window).max(1);
        let title_h = title_lh * title_lines as f32;

        // a point `(dx, dy)` from the stage's center (the stage is the
        // window's box, top -extra / 2)
        let (cx0, cy0) = (w / 2.0, h / 2.0);
        let at = |dx: f32, dy: f32| (cx0 + dx, cy0 + dy);

        let rise = -120.0 * f.rise;
        let mut stage = div()
            .absolute()
            .left_0()
            .top(px(-extra / 2.0))
            .w(px(w))
            .h(px(h))
            .when(k != 1.0, |d| d.transform(ElementTransform::scale(k)));
        // __rays--outer (372px around the 283px box), then --inner (309px)
        stage = stage
            .child(rays(
                &shown.art.rays_outer,
                372.0,
                (cx0, cy0),
                rise,
                f.outer_scale,
                f.rotation,
            ))
            .child(rays(
                &shown.art.rays_inner,
                309.0,
                (cx0, cy0),
                rise,
                f.inner_scale,
                f.rotation,
            ));

        // __panel: top 50% - 120px, height 1 -> panel_h, opacity 0 -> 1
        let (px0, py0) = at(-panel_w / 2.0, -120.0);
        let shown_h = 1.0 + (panel_h - 1.0) * f.panel;
        let message = (lines > 0).then(|| {
            let quote = |c: &'static str| {
                div()
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(c)
            };
            let focused = bp_focus(BP_MESSAGE);
            let card = div()
                .id("cloud-gift-message")
                .relative()
                .h(px(card_h))
                .rounded(px(8.))
                // Big Picture's [data-focus-visible]: a teal tint
                .bg(if focused {
                    gpui::rgba(0x1debe10f)
                } else {
                    white(0.04)
                })
                .overflow_y_scroll()
                .track_scroll(&self.message_scroll)
                .child(
                    div()
                        .py(px(16.))
                        .px(px(28.))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_center()
                                .text_size(px(theme::BODY_SIZE))
                                .line_height(px(shown.line_height))
                                .text_color(hex(theme::SUBTLE))
                                .child(
                                    gpui::StyledText::new(shown.message.clone())
                                        .with_highlights(shown.message_runs.clone()),
                                ),
                        )
                        // ::after: the closing quote, 12px from the right
                        .child(
                            div()
                                .h(px(18.9))
                                .pr(px(12.))
                                .flex()
                                .justify_end()
                                .child(quote("\u{201D}")),
                        ),
                )
                // ::before: top 12px, left 12px
                .child(
                    div()
                        .absolute()
                        .top(px(12.))
                        .left(px(12.))
                        .child(quote("\u{201C}")),
                );
            // outline: 1px rgba(29, 235, 225, .55), offset 2px
            div().relative().child(card).when(focused, |d| {
                d.child(crate::big_picture::components::outline(
                    1.,
                    2.,
                    8.,
                    gpui::rgba(0x1debe18c),
                ))
            })
        });
        let buyer_hover = self.buyer_hover;
        let sender = if bp {
            bp_sender(shown, inner_w, bp_focus(BP_BUYER) || buyer_hover, cx)
        } else {
            div()
                .id("cloud-gift-sender")
                .h(px(40.))
                .max_w(px(inner_w))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .on_hover(cx.listener(|o, hovered: &bool, _, cx| {
                    o.buyer_hover = *hovered;
                    cx.notify();
                }))
                .on_click(|_, _, cx| open_buyer(cx))
                .child(gift_avatar(shown.avatar.clone()))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(theme::BODY_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::BODY))
                        // .link:hover underline
                        .when(buyer_hover, |d| d.underline())
                        .child(shown.buyer_name.clone()),
                )
                .into_any_element()
        };
        let body = div()
            .px(px(24.))
            .flex()
            .flex_col()
            .gap(px(24.))
            // __title: 20px bold, line-height 1.3, letter-spacing 0.2px
            .child(
                div()
                    .min_h(px(title_h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_center()
                    .text_size(px(title_size))
                    .line_height(px(title_lh))
                    .font_weight(FontWeight::BOLD)
                    // Big Picture: #c0c1c7, letter-spacing .21px
                    .text_color(hex(if bp { theme::BODY } else { theme::MUTED }))
                    .when(bp, |d| d.letter_spacing(px(0.21)))
                    .child(shown.title.clone()),
            )
            .children(message)
            .child(div().flex().justify_center().child(sender));
        let accept_button = if bp {
            div().flex().justify_center().child(bp_accept_button(
                !revealed || accepting,
                accepting,
                revealed && bp_focus(BP_ACCEPT),
            ))
        } else {
            div().flex().justify_center().child(
                button("cloud-gift-accept", ButtonTheme::Cloud)
                    .label(tr("notifications_page.cloud_gift_launcher_accept"))
                    .disabled(!revealed || accepting)
                    .on_click(|_, _, cx| accept(cx)),
            )
        };
        // __panel-content: padding 140px 16px 32px inside the 1px border,
        // gap 32px, centered (a taller column overflows on both sides)
        let content = div()
            .absolute()
            .left(px(17.))
            .top(px(141.))
            .w(px(panel_w - 34.0))
            .h(px(panel_h - 172.0))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(32.))
            .child(body)
            .child(accept_button);
        let panel = div()
            .absolute()
            .left(px(px0))
            .top(px(py0))
            .w(px(panel_w))
            .h(px(shown_h))
            .opacity(f.panel)
            .bg(hex(theme::DARK_BACKGROUND))
            .border_1()
            .border_color(theme::border())
            .rounded_bl(px(16.))
            .rounded_br(px(16.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(24.), black(0.5)).blur_radius(px(32.)),
            ])
            .overflow_hidden()
            .child(content)
            // ::before: the 1px teal line along the top, with its glow
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(1.))
                    // 0%: rgba(12,241,202,.15), 22%: #0cf1ca, 78%: #1dcceb,
                    // 100%: rgba(29,204,235,.15)
                    .flex()
                    .child(teal_stretch(0.22, 0x0cf1ca26, 0x0cf1caff))
                    .child(teal_stretch(0.56, 0x0cf1caff, 0x1dccebff))
                    .child(teal_stretch(0.22, 0x1dccebff, 0x1dcceb26))
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(0.), gpui::rgba(0x0cf1caa6)).blur_radius(px(6.)),
                    ]),
            );
        stage = stage.child(panel);

        // __logo: 352px, above the panel; translateY(y) scale(s)
        stage = stage.child(
            img(shown.logo.clone())
                .absolute()
                .left(px(cx0 - LOGO / 2.0))
                .top(px(cy0 - LOGO / 2.0))
                .w(px(LOGO))
                .h(px(LOGO))
                .transform(ElementTransform::translate(px(0.), px(rise)).then_scale(f.logo_scale)),
        );

        // __decide-later: top 50% + 331px + extra, after the
        // reveal (Big Picture's has 4px of padding; focus-visible is its
        // hover look)
        let (lx, ly) = at(-panel_w / 2.0, 331.0 + extra + if bp { 4.0 } else { 0.0 });
        let later_hover = self.later_hover || bp_focus(BP_LATER);
        stage = stage.child(
            div()
                .absolute()
                .left(px(lx))
                .top(px(ly))
                .w(px(panel_w))
                .h(px(20.))
                .flex()
                .justify_center()
                .opacity(if revealed { 1.0 } else { 0.0 })
                .child(
                    div()
                        .id("cloud-gift-later")
                        .text_size(px(theme::BODY_SIZE))
                        .text_color(hex(if later_hover {
                            theme::BODY
                        } else {
                            theme::SUBTLE
                        }))
                        .when(later_hover, |d| d.underline())
                        .when(revealed, |d| {
                            d.cursor_pointer()
                                .on_hover(cx.listener(|o, hovered: &bool, _, cx| {
                                    o.later_hover = *hovered;
                                    cx.notify();
                                }))
                                .on_click(|_, _, cx| dismiss_current(cx))
                        })
                        .child(tr("notifications_page.cloud_gift_launcher_decide_later")),
                ),
        );

        // __overlay: rgba(0, 0, 0, 0.9), opacity 0 -> 1 -> 0 over 0.2s; it
        // takes every press and wheel, only its buttons react
        div()
            .id("cloud-gift-overlay")
            .size_full()
            .opacity(alpha)
            .bg(black(0.9))
            .map(crate::overlay::block_presses)
            .when(!bp, |d| d.track_focus(&self.focus))
            // not a listener: accept can update this overlay (the mock
            // answers at once), which a listener holds
            .when(!bp, |d| {
                d.on_key_down(move |ev: &KeyDownEvent, _, cx| {
                    // the Accept button has focus once the reveal ends
                    let key = ev.keystroke.key.as_str();
                    if revealed && !with(|s| s.accepting) && (key == "enter" || key == "space") {
                        accept(cx);
                    }
                    cx.stop_propagation();
                })
            })
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(stage)
            .into_any_element()
    }
}

// ---- art --------------------------------------------------------------------

/// A rays PNG as an image (its own pixels, drawn at its CSS size).
fn rays_image(png: &[u8]) -> Option<Arc<RenderImage>> {
    let rgba = hydra_media::images::open_bytes(png)?.to_rgba8();
    Some(crate::images::render_image(rgba))
}

/// The modal's images at the window's scale.
struct Art {
    scale: f32,
    size: u32,
    /// logo-figma.svg with the filter, premultiplied RGBA
    logo_rgba: Vec<u8>,
    logo: Arc<RenderImage>,
    /// the shine's mask (logo-vector.png + logo-stroke.png), 0..1
    mask: Vec<f32>,
    rays_outer: Arc<RenderImage>,
    rays_inner: Arc<RenderImage>,
}

/// Premultiplied RGBA -> GPUI's straight BGRA frame.
fn render_premultiplied(rgba: &[u8], size: u32) -> Arc<RenderImage> {
    let mut out = rgba.to_vec();
    for px in out.chunks_exact_mut(4) {
        let a = px[3] as f32 / 255.0;
        if a > 0.0 {
            for c in 0..3 {
                px[c] = ((px[c] as f32 / a).min(255.0)).round() as u8;
            }
        }
        px.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(size, size, out).expect("size matches");
    Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]))
}

impl Art {
    fn render(scale: f32) -> Option<Art> {
        let size = (LOGO * scale).round().max(1.0) as u32;
        let tree = resvg::usvg::Tree::from_data(LOGO_SVG, &resvg::usvg::Options::default()).ok()?;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
        let k = size as f32 / LOGO;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(k, k),
            &mut pixmap.as_mut(),
        );
        let mut logo = pixmap.take();
        for px in logo.chunks_exact_mut(4) {
            let filtered = logo_filter([px[0], px[1], px[2], px[3]]);
            px.copy_from_slice(&filtered);
        }
        let mut mask = vec![0f32; (size * size) as usize];
        // mask-size 194.5px and 191px, mask-position center, layers added
        for (bytes, box_size) in [(LOGO_VECTOR, 194.5f32), (LOGO_STROKE, 191.0)] {
            let Some(img) = hydra_media::images::open_bytes(bytes) else {
                continue;
            };
            let img = img.to_rgba8();
            let (iw, ih) = (img.width() as f32, img.height() as f32);
            let origin = (LOGO - box_size) / 2.0;
            for y in 0..size {
                for x in 0..size {
                    // the pixel center in CSS px, then in the mask image
                    let cx = (x as f32 + 0.5) / k - origin;
                    let cy = (y as f32 + 0.5) / k - origin;
                    if cx < 0.0 || cy < 0.0 || cx >= box_size || cy >= box_size {
                        continue;
                    }
                    let a = sample_alpha(&img, cx / box_size * iw - 0.5, cy / box_size * ih - 0.5);
                    let m = &mut mask[(y * size + x) as usize];
                    *m = *m + a * (1.0 - *m);
                }
            }
        }
        Some(Art {
            scale,
            size,
            logo: render_premultiplied(&logo, size),
            logo_rgba: logo,
            mask,
            rays_outer: rays_image(RAYS_OUTER)?,
            rays_inner: rays_image(RAYS_INNER)?,
        })
    }

    /// The logo with the shine screen-blended in (cloud-gift-logo-shine at
    /// `opacity`, the bar translated by `shift` CSS px).
    fn shine_frame(&self, opacity: f32, shift: f32, bar: &ShineBar) -> Arc<RenderImage> {
        let mut out = self.logo_rgba.clone();
        let k = self.size as f32 / LOGO;
        let (sin, cos) = (-35f32).to_radians().sin_cos();
        // the ::after box: left 78, top 36, 120 x 280; its center moves by `shift`
        let (bx, by) = (78.0 + 60.0 + shift, 36.0 + 140.0);
        for y in 0..self.size {
            for x in 0..self.size {
                let i = (y * self.size + x) as usize;
                let m = self.mask[i];
                if m <= 0.0 {
                    continue;
                }
                let dx = (x as f32 + 0.5) / k - bx;
                let dy = (y as f32 + 0.5) / k - by;
                // into the bar's frame (rotate(35deg) undone)
                let u = dx * cos - dy * sin + 60.0;
                let v = dx * sin + dy * cos;
                let Some(s) = bar.at(u, v) else { continue };
                let a = s[3] * opacity * m;
                if a <= 0.0 {
                    continue;
                }
                let px = &mut out[i * 4..i * 4 + 4];
                let ab = px[3] as f32 / 255.0;
                let mut result = [0f32; 3];
                for c in 0..3 {
                    // unpremultiplied source and backdrop
                    let cs = if s[3] > 0.0 { s[c] / s[3] } else { 0.0 };
                    let cb = if ab > 0.0 {
                        px[c] as f32 / 255.0 / ab
                    } else {
                        0.0
                    };
                    let screen = cb + cs - cb * cs;
                    let mixed = (1.0 - ab) * cs + ab * screen;
                    result[c] = a * mixed + (1.0 - a) * ab * cb;
                }
                let ao = a + ab * (1.0 - a);
                for c in 0..3 {
                    px[c] = (result[c].clamp(0.0, 1.0) * 255.0).round() as u8;
                }
                px[3] = (ao.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        render_premultiplied(&out, self.size)
    }
}

// ---- the message ------------------------------------------------------------

/// The gift's message as the card shows it: tags dropped, blocks and
/// <br> as line breaks, whitespace collapsed like `white-space: normal`,
/// entities decoded and Zalgo marks removed.
pub fn message_text(html: &str) -> String {
    message_rich(html).0
}

/// The inline formatting the sanitizer keeps (`<b>`/`<strong>`, `<i>`/`<em>`,
/// `<u>`, `<s>`; a link keeps only its text).
#[derive(Clone, Copy, Default, PartialEq)]
struct Marks {
    bold: u8,
    italic: u8,
    underline: u8,
    strike: u8,
}

impl Marks {
    fn style(self) -> Option<gpui::HighlightStyle> {
        if self == Marks::default() {
            return None;
        }
        Some(gpui::HighlightStyle {
            font_weight: (self.bold > 0).then_some(gpui::FontWeight::BOLD),
            font_style: (self.italic > 0).then_some(gpui::FontStyle::Italic),
            underline: (self.underline > 0).then(|| gpui::UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            strikethrough: (self.strike > 0).then(|| gpui::StrikethroughStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            ..Default::default()
        })
    }
}

type Runs = Vec<(std::ops::Range<usize>, gpui::HighlightStyle)>;

/// message_text with its formatting: the text and the styled ranges (the
/// card renders the sanitized HTML, so its marks show).
pub fn message_rich(html: &str) -> (String, Runs) {
    // only the allowed tags, without attributes, are left
    let html = hydra_core::html_sanitizer::sanitize_html(html);
    // the text between tags with the marks open there; None is a line break
    let mut pieces: Vec<Option<(String, Marks)>> = Vec::new();
    let mut marks = Marks::default();
    let mut rest = html.as_str();
    let text_piece = |pieces: &mut Vec<Option<(String, Marks)>>, text: &str, marks: Marks| {
        if !text.is_empty() {
            pieces.push(Some((text.to_string(), marks)));
        }
    };
    while !rest.is_empty() {
        let Some(start) = rest.find('<') else {
            text_piece(&mut pieces, rest, marks);
            break;
        };
        text_piece(&mut pieces, &rest[..start], marks);
        let Some(end) = rest[start..].find('>') else {
            text_piece(&mut pieces, &rest[start..], marks);
            break;
        };
        let tag = rest[start + 1..start + end].trim().to_ascii_lowercase();
        rest = &rest[start + end + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        let step = |n: &mut u8| {
            *n = if closing {
                n.saturating_sub(1)
            } else {
                n.saturating_add(1)
            }
        };
        match name.as_str() {
            "br" => pieces.push(None),
            "p" | "blockquote" | "li" | "ul" | "ol" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
            | "hr" => pieces.push(None),
            "b" | "strong" => step(&mut marks.bold),
            "i" | "em" => step(&mut marks.italic),
            "u" => step(&mut marks.underline),
            "s" => step(&mut marks.strike),
            _ => {}
        }
    }
    pieces.push(None);
    // lines: whitespace collapsed and trimmed, empty ones dropped
    let mut text = String::new();
    let mut runs: Runs = Vec::new();
    let mut line = String::new();
    let mut line_runs: Vec<(std::ops::Range<usize>, Marks)> = Vec::new();
    for piece in pieces {
        match piece {
            None => {
                if line.ends_with(' ') {
                    line.pop();
                }
                if !line.is_empty() {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    let offset = text.len();
                    text.push_str(&line);
                    for (range, m) in line_runs.drain(..) {
                        let range = (range.start.min(line.len()))..(range.end.min(line.len()));
                        if let Some(style) = m.style().filter(|_| !range.is_empty()) {
                            runs.push((range.start + offset..range.end + offset, style));
                        }
                    }
                }
                line.clear();
                line_runs.clear();
            }
            Some((segment, m)) => {
                let segment = remove_zalgo(&decode_entities(&segment));
                for c in segment.chars() {
                    let c = if c.is_whitespace() { ' ' } else { c };
                    if c == ' ' && (line.is_empty() || line.ends_with(' ')) {
                        continue;
                    }
                    let start = line.len();
                    line.push(c);
                    match line_runs.last_mut() {
                        Some((range, last)) if *last == m && range.end == start => {
                            range.end = line.len()
                        }
                        _ => line_runs.push((start..line.len(), m)),
                    }
                }
            }
        }
    }
    (text, runs)
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let end = tail.find(';').filter(|&e| e <= 10);
        let decoded = end.and_then(|e| {
            let entity = &tail[1..e];
            let c = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                _ => entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            c.map(|c| (c, e))
        });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = &tail[e + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The combining mark blocks the sanitizer strips (Zalgo text).
fn remove_zalgo(text: &str) -> String {
    text.chars()
        .filter(|&c| {
            !matches!(c as u32,
                0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
        })
        .collect()
}

/// Bilinear alpha (0..1) at image coordinates.
fn sample_alpha(img: &image::RgbaImage, x: f32, y: f32) -> f32 {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let at = |xi: i64, yi: i64| -> f32 {
        if xi < 0 || yi < 0 || xi >= w || yi >= h {
            return 0.0;
        }
        img.get_pixel(xi as u32, yi as u32)[3] as f32 / 255.0
    };
    let (x0, y0) = (x0 as i64, y0 as i64);
    let top = at(x0, y0) * (1.0 - fx) + at(x0 + 1, y0) * fx;
    let bottom = at(x0, y0 + 1) * (1.0 - fx) + at(x0 + 1, y0 + 1) * fx;
    top * (1.0 - fy) + bottom * fy
}

/// `filter: brightness(1.45) saturate(1.25) contrast(1.08)` on a premultiplied
/// pixel: on the unpremultiplied sRGB color, clamped after each function.
fn logo_filter(px: [u8; 4]) -> [u8; 4] {
    let a = px[3] as f32 / 255.0;
    if a <= 0.0 {
        return [0, 0, 0, 0];
    }
    let mut c = [0f32; 3];
    for i in 0..3 {
        c[i] = (px[i] as f32 / 255.0 / a).min(1.0);
    }
    for v in &mut c {
        *v = (*v * 1.45).clamp(0.0, 1.0);
    }
    let s = 1.25f32;
    let [r, g, b] = c;
    c = [
        ((0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b)
            .clamp(0.0, 1.0),
        ((0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b)
            .clamp(0.0, 1.0),
        ((0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b)
            .clamp(0.0, 1.0),
    ];
    for v in &mut c {
        *v = ((*v - 0.5) * 1.08 + 0.5).clamp(0.0, 1.0);
    }
    [
        (c[0] * a * 255.0).round() as u8,
        (c[1] * a * 255.0).round() as u8,
        (c[2] * a * 255.0).round() as u8,
        px[3],
    ]
}

/// The shine's ::after: a 120 x 280 box with the 90deg gradient, blurred by
/// 5px. Separable, so it is a gradient table across and an edge falloff
/// along.
struct ShineBar {
    /// premultiplied RGBA across the bar (u from -20 to 140, 0.25px steps)
    across: Vec<[f32; 4]>,
}

const BAR_FROM: f32 = -20.0;
const BAR_STEP: f32 = 0.25;
const BLUR: f32 = 5.0;

impl ShineBar {
    fn new() -> Self {
        // the gradient stops: (position, rgb, alpha)
        let stops: [(f32, [f32; 3], f32); 9] = [
            (0.0, [0.0, 0.0, 0.0], 0.0),
            (0.15, [29.0, 235.0, 225.0], 0.06),
            (0.30, [29.0, 235.0, 225.0], 0.22),
            (0.43, [210.0, 255.0, 250.0], 0.58),
            (0.50, [255.0, 255.0, 255.0], 0.72),
            (0.57, [210.0, 255.0, 250.0], 0.58),
            (0.70, [29.0, 235.0, 225.0], 0.22),
            (0.85, [29.0, 235.0, 225.0], 0.06),
            (1.0, [0.0, 0.0, 0.0], 0.0),
        ];
        let gradient = |u: f32| -> [f32; 4] {
            if !(0.0..=120.0).contains(&u) {
                return [0.0; 4];
            }
            let p = u / 120.0;
            for pair in stops.windows(2) {
                let (p0, c0, a0) = pair[0];
                let (p1, c1, a1) = pair[1];
                if p <= p1 {
                    let f = if p1 > p0 { (p - p0) / (p1 - p0) } else { 0.0 };
                    // premultiplied interpolation
                    let mut out = [0f32; 4];
                    for c in 0..3 {
                        out[c] = (c0[c] / 255.0 * a0) * (1.0 - f) + (c1[c] / 255.0 * a1) * f;
                    }
                    out[3] = a0 * (1.0 - f) + a1 * f;
                    return out;
                }
            }
            [0.0; 4]
        };
        let count = ((140.0 - BAR_FROM) / BAR_STEP) as usize + 1;
        let radius = (BLUR * 3.0 / BAR_STEP) as i64;
        let weights: Vec<f32> = (-radius..=radius)
            .map(|i| {
                let d = i as f32 * BAR_STEP;
                (-(d * d) / (2.0 * BLUR * BLUR)).exp()
            })
            .collect();
        let total: f32 = weights.iter().sum();
        let across = (0..count)
            .map(|i| {
                let u = BAR_FROM + i as f32 * BAR_STEP;
                let mut acc = [0f32; 4];
                for (j, w) in weights.iter().enumerate() {
                    let g = gradient(u + (j as i64 - radius) as f32 * BAR_STEP);
                    for c in 0..4 {
                        acc[c] += g[c] * w;
                    }
                }
                acc.map(|v| v / total)
            })
            .collect();
        ShineBar { across }
    }

    /// The blurred bar at (u across, v along from its center), premultiplied.
    fn at(&self, u: f32, v: f32) -> Option<[f32; 4]> {
        let i = ((u - BAR_FROM) / BAR_STEP).round();
        if i < 0.0 || i as usize >= self.across.len() {
            return None;
        }
        // the 280px box's ends, blurred
        let along = normal_cdf((140.0 - v) / BLUR) - normal_cdf((-140.0 - v) / BLUR);
        if along <= 0.0 {
            return None;
        }
        Some(self.across[i as usize].map(|c| c * along))
    }
}

/// Standard normal CDF (Abramowitz-Stegun 7.1.26 erf).
fn normal_cdf(x: f32) -> f32 {
    let z = x / std::f32::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z.abs());
    let y = 1.0
        - (((((1.061_405_4 * t - 1.453_152_1) * t) + 1.421_413_7) * t - 0.284_496_74) * t
            + 0.254_829_6)
            * t
            * (-z * z).exp();
    let erf = if z >= 0.0 { y } else { -y };
    0.5 * (1.0 + erf)
}

/// cubic-bezier(x1, y1, x2, y2) at progress `x`.
fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let bez = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..32 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, x1, x2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez((lo + hi) / 2.0, y1, y2)
}

fn ease_out(x: f32) -> f32 {
    cubic_bezier(0.0, 0.0, 0.58, 1.0, x.clamp(0.0, 1.0))
}

/// cloud-gift-logo-shine at `tau` seconds into its 10s cycle: (opacity,
/// translateX). Keyframes 0% / 1% / 11% / 12%, ease-out per segment.
fn shine_at(tau: f32) -> (f32, f32) {
    if tau < 0.1 {
        (0.2 * ease_out(tau / 0.1), -200.0)
    } else if tau < 1.1 {
        (0.2, -200.0 + 480.0 * ease_out((tau - 0.1) / 1.0))
    } else if tau < 1.2 {
        (0.2 * (1.0 - ease_out((tau - 1.1) / 0.1)), 280.0)
    } else {
        (0.0, 280.0)
    }
}

/// One stretch of the panel's top line: `share` of the width, `from` -> `to`.
fn teal_stretch(share: f32, from: u32, to: u32) -> gpui::Div {
    div().h_full().w(gpui::relative(share)).bg(linear_gradient(
        90.,
        linear_color_stop(gpui::rgba(from), 0.0),
        linear_color_stop(gpui::rgba(to), 1.0),
    ))
}
