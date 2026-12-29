//! Custom achievement notifications.
//!
//! - Linux: the unlock goes to the focused main window, where a layer plays
//!   the card over the page (fixed, anchored by the position, never taking
//!   the mouse); when the main window isn't focused the OS notification goes
//!   out instead. A new run plays the sound.
//! - Windows: its own frameless, transparent, always-on-top window on the
//!   primary display's corner (or edge centre), click-through, off the
//!   taskbar, never taking the focus, opened with the first card and closed
//!   when the queue empties. Each card waits for its icon (2s at most) and
//!   the first of a batch plays the sound. When the window can't open, the
//!   batch goes to OS notifications. The window is on screen only while a
//!   card plays: hidden while it waits for a card's icon and while it is
//!   held empty for a shadPS4 session.

pub mod card;

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Entity, Global, IntoElement,
    ParentElement, Render, RenderImage, SharedString, Styled, Task, Window, div,
    prelude::FluentBuilder,
};
use hydra_core::achievement_watcher::NotificationInfo;
use hydra_media::images::{self as media, Source};
use serde_json::Value;

use card::{CLOSING, CardData, OPENING, SHOWN};

use crate::app::{self, tr};

/// How long a card waits for its icon.
const ICON_TIMEOUT: Duration = Duration::from_millis(2_000);

/// The window host (Windows); the in-app overlay elsewhere.
fn windowed() -> bool {
    cfg!(windows)
}

/// What a batch falls back to when the window can't open.
type Fallback = Box<dyn FnOnce(&mut App, usize, bool)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Host {
    Window,
    Layer,
    InGame,
}

struct Batch {
    fallback: Fallback,
    completed: usize,
    sounded: bool,
}

/// One queued notification.
struct Item {
    id: u64,
    batch: u64,
    preview: bool,
    data: CardData,
    /// the icon is in, or its 2s ran out (the window host waits for it)
    ready: bool,
    /// (title lines, description lines), measured on its first frame
    measured: Option<(usize, usize, usize)>,
}

/// The queue and the clock both hosts play from.
pub struct Overlay {
    /// the first one is on screen
    queue: VecDeque<Item>,
    position: String,
    /// the current card's clock
    started: Option<Instant>,
    next_id: u64,
    next_batch: u64,
    host: Option<Host>,
    batches: BTreeMap<u64, Batch>,
    /// the batch whose first card played the sound
    sounded_batch: Option<u64>,
    /// the quiet stretch between the shine and the closing: one wake-up
    /// instead of a frame per vsync
    wake: Option<Task<()>>,
    /// HYDRA_DEV_NOTIFICATION_PIN: the card held at this time (ms)
    pinned: Option<f32>,
    /// the textures were made (dropped once the queue empties)
    painted: bool,
    /// the Windows host's window
    window: Option<AnyWindowHandle>,
    /// held before a shadPS4 launch: the window stays open empty until no
    /// game runs
    held: bool,
}

struct OverlayGlobal(Entity<Overlay>);

impl Global for OverlayGlobal {}

pub fn install(cx: &mut App) {
    let pinned = std::env::var("HYDRA_DEV_NOTIFICATION_PIN")
        .ok()
        .and_then(|v| v.parse().ok());
    let entity = cx.new(|_| Overlay {
        queue: VecDeque::new(),
        position: "top-left".into(),
        started: None,
        next_id: 0,
        next_batch: 0,
        host: None,
        batches: BTreeMap::new(),
        sounded_batch: None,
        wake: None,
        pinned,
        painted: false,
        window: None,
        held: false,
    });
    cx.set_global(OverlayGlobal(entity));
    // the screenshot toasts use this window on Windows
    crate::screenshots::set_toast_presenter(std::rc::Rc::new(ScreenshotPresenter));
    // HYDRA_DEV_NOTIFICATION_HOLD=<seconds>: the held window then, as
    // before a shadPS4 launch (test windows never launch one)
    if windowed()
        && let Some(after) = std::env::var("HYDRA_DEV_NOTIFICATION_HOLD")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
    {
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_secs_f32(after))
                .await;
            let _ = cx.update(|cx| hold_window(&position(), cx));
        })
        .detach();
    }
    // HYDRA_DEV_ACHIEVEMENT_TEST=<seconds>[:plain|rare|platinum|combined]:
    // the test notification then (one of its three cards, or all)
    if let Ok(spec) = std::env::var("HYDRA_DEV_ACHIEVEMENT_TEST") {
        let (after, kind) = spec.split_once(':').unwrap_or((spec.as_str(), ""));
        let kind = kind.to_string();
        if let Ok(after) = after.parse::<f32>() {
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_secs_f32(after))
                    .await;
                if kind == "combined" {
                    let _ = cx.update(|cx| enqueue_combined(3, 12, Box::new(|_, _, _| {}), cx));
                    return;
                }
                // `:screenshot` / `:screenshot-error`: a screenshot toast
                if let Some(variant) = ["screenshot", "screenshot-error"]
                    .into_iter()
                    .find(|v| *v == kind)
                {
                    let toast = crate::screenshots::ToastContent {
                        title: tr(if variant == "screenshot" {
                            "screenshots_capture.captured"
                        } else {
                            "screenshots_capture.capture_failed"
                        })
                        .to_string(),
                        description: "Cyberpunk 2077".into(),
                        variant,
                    };
                    let _ = cx.update(|cx| enqueue_screenshot(&position(), toast, cx));
                    return;
                }
                let index = ["plain", "rare", "platinum"]
                    .iter()
                    .position(|k| *k == kind);
                let list: Vec<NotificationInfo> = test_achievements()
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| index.is_none_or(|k| k == *i))
                    .map(|(_, a)| a)
                    .collect();
                let _ = cx.update(|cx| enqueue(&position(), list, Box::new(|_, _, _| {}), cx));
            })
            .detach();
        }
    }
}

pub fn entity(cx: &App) -> Option<Entity<Overlay>> {
    cx.try_global::<OverlayGlobal>().map(|g| g.0.clone())
}

fn pref_bool(p: &serde_json::Map<String, Value>, key: &str) -> Option<bool> {
    p.get(key).and_then(Value::as_bool)
}

/// The `achievementCustomNotificationPosition` preference, "top-left" when
/// unset.
fn position() -> String {
    std::env::var("HYDRA_DEV_NOTIFICATION_POSITION")
        .ok()
        .filter(|p| !p.is_empty())
        .or_else(|| {
            crate::services::prefs::get()
                .get("achievementCustomNotificationPosition")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "top-left".into())
}

/// On unless `achievementCustomNotificationsEnabled` is false; never on
/// macOS.
pub fn custom_enabled() -> bool {
    pref_bool(
        &crate::services::prefs::get(),
        "achievementCustomNotificationsEnabled",
    ) != Some(false)
        && !cfg!(target_os = "macos")
}

/// Shows unlocks as custom notifications. True when the notification is
/// taken care of: Linux shows it in the focused main window (false when it
/// isn't focused: the caller sends the OS notification); Windows queues it
/// in the notification window, with `fallback` (the OS notification) if
/// that window can't open.
pub fn publish(achievements: &[NotificationInfo], fallback: Fallback, cx: &mut App) -> bool {
    if !custom_enabled() || achievements.is_empty() {
        return false;
    }
    if !windowed()
        && !crate::shell::main_window_active(cx)
        && !crate::game_overlay::in_game_available(cx)
    {
        return false;
    }
    enqueue(&position(), achievements.to_vec(), fallback, cx);
    true
}

/// The combined unlock notification (Windows only): "New achievements",
/// "N achievements on M games".
pub fn publish_combined(
    games: usize,
    achievements: usize,
    fallback: Fallback,
    cx: &mut App,
) -> bool {
    if !custom_enabled() || (!windowed() && !crate::game_overlay::in_game_available(cx)) {
        return false;
    }
    enqueue_combined(games, achievements, fallback, cx);
    true
}

/// The test notification's achievements: a plain, a rare hidden and a
/// platinum one.
fn test_achievements() -> Vec<NotificationInfo> {
    let test = |rare: bool, hidden: bool, platinum: bool| NotificationInfo {
        title: tr("notifications.test_achievement_notification_title").to_string(),
        description: Some(
            tr("notifications.test_achievement_notification_description").to_string(),
        ),
        icon_url: "https://cdn.losbroxas.org/favicon.svg".into(),
        points: Some(2440),
        hidden,
        rare,
        platinum,
    };
    vec![
        test(false, false, false),
        test(true, true, false),
        test(false, false, true),
    ]
}

/// Settings' "Test notification": Linux shows it in the focused (settings)
/// window, Windows in the notification window.
pub fn show_test(cx: &mut App) {
    if cfg!(target_os = "macos") {
        return;
    }
    enqueue(&position(), test_achievements(), Box::new(|_, _, _| {}), cx);
}

pub(crate) fn preview_achievement(info: Option<NotificationInfo>, cx: &mut App) {
    if let Some(info) = info.or_else(|| test_achievements().into_iter().next()) {
        push_preview(card_of(&info), info.icon_url, cx);
    }
}

pub(crate) fn preview_combined(count: usize, cx: &mut App) {
    push_preview(combined_card(1, count), String::new(), cx);
}

pub(crate) fn preview_screenshot(game: String, failed: bool, cx: &mut App) {
    let title = tr(if failed {
        "screenshots_capture.capture_failed"
    } else {
        "screenshots_capture.captured"
    });
    push_preview(
        screenshot_card(&crate::screenshots::ToastContent {
            title: title.to_string(),
            description: game,
            variant: if failed {
                "screenshot-error"
            } else {
                "screenshot"
            },
        }),
        String::new(),
        cx,
    );
}

fn push_preview(mut card: CardData, icon: String, cx: &mut App) {
    card.description = if card.description.is_empty() {
        tr("overlay_panel.preview")
    } else {
        format!("{} · {}", tr("overlay_panel.preview"), card.description).into()
    };
    push_batch(
        &position(),
        vec![(card, icon)],
        Box::new(|_, _, _| {}),
        Delivery::Preview,
        cx,
    );
}

fn card_of(info: &NotificationInfo) -> CardData {
    CardData {
        title: info.title.clone().into(),
        description: info.description.clone().unwrap_or_default().into(),
        icon: None,
        hidden: info.hidden,
        rare: info.rare,
        platinum: info.platinum,
        points: info.points.map(|p| SharedString::from(format!("+{p}"))),
        variant: None,
    }
}

/// The combined request's content.
fn combined_card(games: usize, achievements: usize) -> CardData {
    let achievements_label = app::tr_count(
        "achievement.new_achievements_achievement_count",
        achievements as f64,
        &[],
    );
    let games_label = app::tr_count("achievement.new_achievements_game_count", games as f64, &[]);
    CardData {
        title: tr("achievement.new_achievements"),
        description: app::tr_with(
            "achievement.new_achievements_description",
            &[
                ("achievements", achievements_label.to_string().into()),
                ("games", games_label.to_string().into()),
            ],
        ),
        icon: None,
        hidden: false,
        rare: false,
        platinum: false,
        points: None,
        variant: None,
    }
}

/// Queues one batch of unlocks.
fn enqueue(position: &str, achievements: Vec<NotificationInfo>, fallback: Fallback, cx: &mut App) {
    if achievements.is_empty() {
        return;
    }
    let cards = achievements
        .iter()
        .map(|info| (card_of(info), info.icon_url.clone()))
        .collect();
    push_batch(position, cards, fallback, Delivery::Any, cx);
}

fn enqueue_combined(games: usize, achievements: usize, fallback: Fallback, cx: &mut App) {
    push_batch(
        &position(),
        vec![(combined_card(games, achievements), String::new())],
        fallback,
        Delivery::WindowOrGame,
        cx,
    );
}

/// The screenshot feedback's toasts on the Windows notification window;
/// the window opens with the toast, so a game starting keeps nothing warm,
/// except before a shadPS4 launch (`hold`), when it is created ahead and
/// kept.
struct ScreenshotPresenter;

impl crate::screenshots::ToastPresenter for ScreenshotPresenter {
    fn present(
        &self,
        position: &str,
        toast: &crate::screenshots::ToastContent,
        cx: &mut App,
    ) -> bool {
        if !windowed() && !crate::game_overlay::in_game_available(cx) {
            return false;
        }
        if windowed() {
            let (position, toast) = (position.to_string(), toast.clone());
            crate::ui_thread::invoke(move |cx| enqueue_screenshot(&position, toast, cx));
        } else {
            enqueue_screenshot(position, toast.clone(), cx);
        }
        true
    }

    /// The empty window now, held. UI thread.
    fn hold(&self, position: &str, cx: &mut App) {
        if windowed() {
            hold_window(position, cx);
        }
    }

    /// The held window goes once its queue is empty.
    fn release_warm(&self) {
        crate::ui_thread::invoke(|cx| {
            let Some(overlay) = entity(cx) else { return };
            let held = overlay.update(cx, |o, _| std::mem::replace(&mut o.held, false));
            if held {
                close_window(&overlay, cx);
            }
        });
    }
}

/// The empty notification window, opened and held before a game launch.
fn hold_window(position: &str, cx: &mut App) {
    let Some(overlay) = entity(cx) else { return };
    overlay.update(cx, |o, _| {
        o.held = true;
        if o.queue.is_empty() {
            o.position = position.to_string();
        }
    });
    if !open_window(&overlay, cx) {
        overlay.update(cx, |o, _| o.held = false);
    }
}

/// Queues a screenshot toast: a queued toast of the same variant gives way
/// to the new one (not the one on screen); the OS notification if the
/// window can't open.
fn enqueue_screenshot(position: &str, toast: crate::screenshots::ToastContent, cx: &mut App) {
    if let Some(entity) = entity(cx) {
        entity.update(cx, |o, _| {
            let playing = o.started.is_some();
            let mut index = 0;
            o.queue.retain(|item| {
                let on_screen = index == 0 && playing;
                index += 1;
                on_screen || item.data.variant != Some(toast.variant)
            });
            o.batches
                .retain(|batch, _| o.queue.iter().any(|item| item.batch == *batch));
        });
    }
    push_batch(
        position,
        vec![(screenshot_card(&toast), String::new())],
        Box::new(move |_, _, _| {
            crate::services::notify::show_silent(toast.title, toast.description)
        }),
        Delivery::WindowOrGame,
        cx,
    );
}

fn screenshot_card(toast: &crate::screenshots::ToastContent) -> CardData {
    CardData {
        title: toast.title.clone().into(),
        description: toast.description.clone().into(),
        icon: None,
        hidden: false,
        rare: false,
        platinum: false,
        points: None,
        variant: Some(toast.variant),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Delivery {
    Any,
    WindowOrGame,
    Preview,
}

fn push_batch(
    position: &str,
    cards: Vec<(CardData, String)>,
    fallback: Fallback,
    delivery: Delivery,
    cx: &mut App,
) {
    let Some(entity) = entity(cx) else {
        fallback(cx, 0, true);
        return;
    };
    let starts_run = entity.read(cx).queue.is_empty();
    let host = if !starts_run {
        entity.read(cx).host
    } else if crate::game_overlay::start_card(cx) {
        Some(Host::InGame)
    } else if delivery == Delivery::Preview {
        None
    } else if windowed() {
        Some(Host::Window)
    } else if delivery == Delivery::Any && crate::shell::main_window_active(cx) {
        Some(Host::Layer)
    } else {
        None
    };
    let Some(host) = host.filter(|host| match delivery {
        Delivery::Any => true,
        Delivery::WindowOrGame => *host != Host::Layer,
        Delivery::Preview => *host == Host::InGame,
    }) else {
        fallback(cx, 0, true);
        return;
    };
    let size = (64.0 * app::scale()).ceil() as u32;
    entity.update(cx, |o, cx| {
        o.host = Some(host);
        o.position = position.to_string();
        o.next_batch += 1;
        let batch = o.next_batch;
        o.batches.insert(
            batch,
            Batch {
                fallback,
                completed: 0,
                sounded: false,
            },
        );
        for (data, url) in cards {
            o.next_id += 1;
            let id = o.next_id;
            // the in-app layer loads the icon while the card plays; the
            // window host waits for it (2s at most)
            o.queue.push_back(Item {
                id,
                batch,
                preview: delivery == Delivery::Preview,
                data,
                ready: host == Host::Layer || url.is_empty(),
                measured: None,
            });
            if !url.is_empty() {
                let weak = cx.entity().downgrade();
                // the icon, or the Hydra logo at once when it fails (else
                // after the 2s timeout)
                load_icon(url, size, move |image, cx| {
                    let _ = weak.update(cx, |o, cx| {
                        if let Some(item) = o.queue.iter_mut().find(|i| i.id == id) {
                            if image.is_some() {
                                item.data.icon = image;
                            }
                            item.ready = true;
                            cx.notify();
                        }
                    });
                });
                if host != Host::Layer {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(ICON_TIMEOUT).await;
                        let _ = this.update(cx, |o, cx| {
                            if let Some(item) = o.queue.iter_mut().find(|i| i.id == id) {
                                item.ready = true;
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                }
            }
        }
        if starts_run && host == Host::Layer {
            o.started = Some(Instant::now());
            crate::services::achievements::play_sound();
            if let Some(batch) = o.batches.get_mut(&batch) {
                batch.sounded = true;
            }
        }
        cx.notify();
    });
    if host == Host::Window && !open_window(&entity, cx) {
        fallback_run(&entity, cx);
    }
}

fn fallback_run(entity: &Entity<Overlay>, cx: &mut App) {
    let batches = entity.update(cx, |overlay, cx| {
        overlay.queue.clear();
        overlay.host = None;
        overlay.started = None;
        overlay.wake = None;
        cx.notify();
        std::mem::take(&mut overlay.batches)
    });
    for (_, batch) in batches {
        (batch.fallback)(cx, batch.completed, !batch.sounded);
    }
}

pub(crate) fn reroute(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    if entity.read(cx).host != Some(Host::InGame) {
        return;
    }
    let host = if windowed() {
        Host::Window
    } else if crate::shell::main_window_active(cx) {
        Host::Layer
    } else {
        fallback_run(&entity, cx);
        return;
    };
    entity.update(cx, |overlay, cx| {
        overlay.queue.retain(|item| !item.preview);
        overlay
            .batches
            .retain(|batch, _| overlay.queue.iter().any(|item| item.batch == *batch));
        overlay.host = (!overlay.queue.is_empty()).then_some(host);
        overlay.started = None;
        overlay.wake = None;
        for item in &mut overlay.queue {
            item.measured = None;
            if host == Host::Layer {
                item.ready = true;
            }
        }
        cx.notify();
    });
    if host == Host::Window && !entity.read(cx).queue.is_empty() && !open_window(&entity, cx) {
        fallback_run(&entity, cx);
    }
}

pub(crate) fn in_game_content(cx: &App) -> (bool, Option<String>) {
    let Some(entity) = entity(cx) else {
        return (false, None);
    };
    let overlay = entity.read(cx);
    if overlay.host != Some(Host::InGame) || overlay.queue.is_empty() {
        return (false, None);
    }
    (
        true,
        NotificationWindow::card_due(overlay).then(|| overlay.position.clone()),
    )
}

pub(crate) fn in_game_animating(cx: &App) -> bool {
    let Some(entity) = entity(cx) else {
        return false;
    };
    let overlay = entity.read(cx);
    overlay.pinned.is_none()
        && overlay
            .started
            .is_none_or(|started| !is_holding(started.elapsed().as_secs_f32() * 1000.0))
}

pub(crate) fn in_game_notification_status(cx: &App) -> (Option<(SharedString, bool)>, usize) {
    let Some(entity) = entity(cx) else {
        return (None, 0);
    };
    let overlay = entity.read(cx);
    if overlay.host != Some(Host::InGame) {
        return (None, 0);
    }
    let active = overlay
        .queue
        .front()
        .filter(|_| overlay.started.is_some())
        .map(|item| (item.data.title.clone(), item.preview));
    let pending = overlay.queue.len() - usize::from(active.is_some());
    (active, pending)
}

fn is_holding(elapsed_ms: f32) -> bool {
    (OPENING..SHOWN).contains(&elapsed_ms)
}

/// The icon at `size` device pixels (SVGs through resvg), on the loader's
/// workers.
fn load_icon(
    url: String,
    size: u32,
    done: impl FnOnce(Option<Arc<RenderImage>>, &mut App) + Send + 'static,
) {
    app::loader().run(move |http| {
        let Some(bytes) = media::fetch(http, &Source::Url(url.clone())) else {
            crate::ui_thread::invoke(move |cx| done(None, cx));
            return;
        };
        let svg = url.to_lowercase().ends_with(".svg")
            || String::from_utf8_lossy(&bytes[..bytes.len().min(256)]).contains("<svg");
        let rgba = if svg {
            crate::images::rasterize_svg(&bytes, size)
        } else {
            media::open_bytes(&bytes).map(|img| {
                hydra_anim::resize::resize_exact(
                    &img,
                    size,
                    size,
                    image::imageops::FilterType::CatmullRom,
                )
                .into_rgba8()
            })
        };
        let Some(rgba) = rgba else {
            log::warn!(target: "achievements", "notification icon: failed to load {url}");
            crate::ui_thread::invoke(move |cx| done(None, cx));
            return;
        };
        let image = crate::images::render_image(rgba);
        crate::ui_thread::invoke(move |cx| done(Some(image), cx));
    });
}

impl Overlay {
    pub(crate) fn in_game_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        (self.host == Some(Host::InGame))
            .then(|| self.card(window, cx))
            .flatten()
    }

    fn finish_current(&mut self) {
        if let Some(item) = self.queue.pop_front() {
            if self
                .queue
                .front()
                .is_none_or(|next| next.batch != item.batch)
            {
                self.batches.remove(&item.batch);
            } else if let Some(batch) = self.batches.get_mut(&item.batch) {
                batch.completed += 1;
            }
        }
        if self.queue.is_empty() {
            self.host = None;
        }
    }

    /// The card on screen this frame (the 360x180 box), advancing the
    /// queue; None when nothing plays.
    fn card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let now = Instant::now();
        loop {
            // the window host starts a card once its icon is ready
            if self.started.is_none()
                && let Some(item) = self.queue.front()
                && item.ready
            {
                self.started = Some(now);
                let batch = item.batch;
                // (a screenshot toast plays none)
                if self.sounded_batch != Some(batch)
                    && item.data.variant.is_none()
                    && let Some(batch_state) = self.batches.get_mut(&batch)
                    && !batch_state.sounded
                {
                    // the first of a batch plays the sound
                    self.sounded_batch = Some(batch);
                    batch_state.sounded = true;
                    crate::services::achievements::play_sound();
                }
            }
            let Some(started) = self.started else { break };
            if self.queue.is_empty() {
                self.started = None;
                break;
            }
            let t = now.duration_since(started).as_secs_f32() * 1000.0;
            // the closing done: the next one starts at once
            if self.pinned.is_none() && t >= SHOWN + CLOSING {
                self.finish_current();
                self.started = None;
                if self.host == Some(Host::Layer) && !self.queue.is_empty() {
                    self.started = Some(now);
                }
                continue;
            }
            break;
        }
        let (Some(started), Some(item)) = (self.started, self.queue.front_mut()) else {
            if self.painted {
                self.painted = false;
                card::release(window);
            }
            self.wake = None;
            return None;
        };
        self.painted = true;
        let t = self
            .pinned
            .unwrap_or_else(|| now.duration_since(started).as_secs_f32() * 1000.0);
        let measured = *item
            .measured
            .get_or_insert_with(|| card::measure(&item.data, window));
        let frame = card::frame_for(t);
        // 1.8s to 4s nothing moves: one wake-up at the closing
        if self.host != Some(Host::InGame) && self.pinned.is_none() {
            if is_holding(t) {
                if self.wake.is_none() {
                    let wait = Duration::from_secs_f32((SHOWN - t) / 1000.0);
                    self.wake = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(wait).await;
                        let _ = this.update(cx, |o, cx| {
                            o.wake = None;
                            cx.notify();
                        });
                    }));
                }
            } else {
                self.wake = None;
                window.request_animation_frame();
            }
        }
        let position = self.position.as_str();
        let right = position.ends_with("right");
        let bottom = position.starts_with("bottom");
        Some(card::render(
            &item.data, measured, &frame, right, bottom, window,
        ))
    }
}

impl Render for Overlay {
    /// The in-app overlay (Linux): over the whole window, anchored by the
    /// position, never taking the mouse. The window host draws in its own
    /// window instead.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.host != Some(Host::Layer) {
            return div().into_any_element();
        }
        let Some(card) = self.card(window, cx) else {
            return div().into_any_element();
        };
        let position = self.position.as_str();
        let right = position.ends_with("right");
        let bottom = position.starts_with("bottom");
        let center = position.ends_with("center");
        div()
            .size_full()
            .flex()
            .map(|d| match (right, center) {
                (true, _) => d.justify_end(),
                (_, true) => d.justify_center(),
                _ => d.justify_start(),
            })
            .map(|d| {
                if bottom {
                    d.items_end()
                } else {
                    d.items_start()
                }
            })
            .child(card)
            .into_any_element()
    }
}

// ---- the window host (Windows) ------------------------------------------

/// The notification window's root: the overlay's card, nothing else (the
/// window is transparent).
struct NotificationWindow {
    overlay: Entity<Overlay>,
    /// The window is on screen. It opens hidden, shows without taking the
    /// focus once a card's content is ready and hides when the card is
    /// done, so it is hidden while no card plays: held empty before a
    /// shadPS4 launch, or waiting for the next card's icon.
    shown: bool,
    _observe: gpui::Subscription,
}

impl NotificationWindow {
    /// A card can start (its icon is ready) or is playing.
    fn card_due(overlay: &Overlay) -> bool {
        overlay.started.is_some() || overlay.queue.front().is_some_and(|item| item.ready)
    }

    /// Shows the window once a card is due: a hidden window draws nothing
    /// (no frames reach it), so the overlay's changes show it.
    fn show_if_due(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shown
            && self.overlay.read(cx).host == Some(Host::Window)
            && Self::card_due(self.overlay.read(cx))
        {
            self.shown = true;
            window.set_visible(true);
        }
    }
}

impl Render for NotificationWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = self.overlay.update(cx, |o, cx| {
            (o.host == Some(Host::Window))
                .then(|| o.card(window, cx))
                .flatten()
        });
        let done = card.is_none()
            && self
                .overlay
                .read(cx)
                .queue
                .front()
                .is_none_or(|item| item.ready);
        let held = self.overlay.read(cx).held;
        if done && !held && self.overlay.read(cx).queue.is_empty() {
            // the card is done with nothing queued: the window goes
            let overlay = self.overlay.clone();
            cx.defer(move |cx| close_window(&overlay, cx));
        } else if card.is_none() && self.shown {
            // the card is done: the window stays (held, or the next card
            // waits for its icon) off screen
            self.shown = false;
            window.set_visible(false);
        }
        div().size_full().children(card)
    }
}

/// The window's place: the primary display's corner or edge centre, in
/// logical pixels.
fn window_origin(position: &str, cx: &App) -> gpui::Point<gpui::Pixels> {
    use gpui::{point, px};
    let bounds = cx.primary_display().map(|d| d.bounds()).unwrap_or_else(|| {
        gpui::Bounds::new(point(px(0.), px(0.)), gpui::size(px(1920.), px(1080.)))
    });
    let (x, y) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let left = if position.ends_with("center") {
        x + (w - card::WIDTH) / 2.0
    } else if position.ends_with("right") {
        x + w - card::WIDTH
    } else {
        x
    };
    let top = if position.starts_with("bottom") {
        y + h - card::HEIGHT
    } else {
        y
    };
    // a test run (hydra_core::test_mode) never shows a window on the
    // desktop: the host opens just left of it, where PrintWindow still
    // reads it (`notifshot` in HYDRA_MAIN_SCRIPT)
    if hydra_core::test_mode::account_writes_blocked() {
        return point(px((x - card::WIDTH - 100.0).round()), px(top.round()));
    }
    point(px(left.round()), px(top.round()))
}

/// The Windows host's window while it is open (the test scripts' capture).
pub fn host_window(cx: &App) -> Option<AnyWindowHandle> {
    entity(cx).and_then(|overlay| overlay.read(cx).window)
}

/// The window, created with the first card. False when it can't open.
fn open_window(overlay: &Entity<Overlay>, cx: &mut App) -> bool {
    if overlay.read(cx).window.is_some() {
        return true;
    }
    let origin = window_origin(&overlay.read(cx).position, cx);
    let options = gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::new(
            origin,
            gpui::size(gpui::px(card::WIDTH), gpui::px(card::HEIGHT)),
        ))),
        titlebar: None,
        focus: false,
        show: true,
        kind: gpui::WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: None,
        display_id: cx.primary_display().map(|d| d.id()),
        #[cfg(windows)]
        windows_window_background: gpui::WindowsWindowBackground::Transparent,
        // a test run's host is off the desktop (window_origin): keep those
        // bounds instead of the display's default (centered, full size)
        keep_given_bounds: hydra_core::test_mode::account_writes_blocked(),
        ..Default::default()
    };
    let overlay_for_view = overlay.clone();
    let result = cx.open_window(options, move |window, cx| {
        click_through(window);
        // off screen until a card is due (a held window stays hidden).
        // Opened shown so it lands at its bounds without taking the focus,
        // then hidden at once, before anything is drawn.
        let shown = overlay_for_view.read(cx).host == Some(Host::Window)
            && NotificationWindow::card_due(overlay_for_view.read(cx));
        if !shown {
            window.set_visible(false);
        }
        cx.new(|cx| NotificationWindow {
            _observe: cx.observe_in(
                &overlay_for_view,
                window,
                |this: &mut NotificationWindow, _, window, cx| {
                    this.show_if_due(window, cx);
                    cx.notify();
                },
            ),
            overlay: overlay_for_view,
            shown,
        })
    });
    match result {
        Ok(handle) => {
            overlay.update(cx, |o, _| o.window = Some(handle.into()));
            true
        }
        Err(error) => {
            log::error!(target: "achievements", "Achievement notification host failed: {error}");
            false
        }
    }
}

/// The notification settings changed, so what shows (and where) starts
/// over: the queue is dropped and the Windows host closes; the next unlock
/// opens it at the new position.
pub fn dispose(cx: &mut App) {
    let Some(overlay) = entity(cx) else { return };
    overlay.update(cx, |o, cx| {
        o.queue.clear();
        o.batches.clear();
        o.host = None;
        o.started = None;
        o.wake = None;
        o.sounded_batch = None;
        o.held = false;
        cx.notify();
    });
    close_window(&overlay, cx);
}

fn close_window(overlay: &Entity<Overlay>, cx: &mut App) {
    let window = overlay.update(cx, |o, _| {
        if o.queue.is_empty() {
            o.started = None;
            (!o.held).then(|| o.window.take()).flatten()
        } else {
            None
        }
    });
    if let Some(window) = window {
        let _ = window.update(cx, |_, window, _| window.remove_window());
    }
}

/// Click-through and never active: the clicks go to whatever is under the
/// window, which never activates. GPUI's pop-up keeps a DWM frame, which
/// Windows 11 outlines in gray and rounds: neither is drawn here.
#[cfg(windows)]
fn click_through(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetWindowLongPtrW, LWA_ALPHA, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOZORDER, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
        WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME,
    };
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let window = win32.hwnd.get();
    crate::ui_thread::defer(move || {
        let hwnd = window as windows_sys::Win32::Foundation::HWND;
        // SAFETY: the window is ours and alive for the call.
        unsafe {
            if windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) == 0 {
                return;
            }
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                ex_style | (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) as isize,
            );
            // a layered window is invisible until it has attributes
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY as u32,
                std::ptr::from_ref(&DWMNCRP_DISABLED).cast(),
                std::mem::size_of_val(&DWMNCRP_DISABLED) as u32,
            );
            // Windows 11 only (22000+); older versions refuse the attributes
            let no_border: u32 = DWMWA_COLOR_NONE;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                &no_border as *const u32 as *const core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let square = DWMWCP_DONOTROUND;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &square as *const i32 as *const core::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let mut client = RECT::default();
            let mut origin = POINT::default();
            if GetClientRect(hwnd, &mut client) != 0 && ClientToScreen(hwnd, &mut origin) != 0 {
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                SetWindowLongPtrW(
                    hwnd,
                    GWL_STYLE,
                    (style & !((WS_CAPTION | WS_THICKFRAME) as isize)) | WS_POPUP as isize,
                );
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    origin.x,
                    origin.y,
                    client.right,
                    client.bottom,
                    SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    });
}

#[cfg(not(windows))]
fn click_through(_window: &Window) {}
