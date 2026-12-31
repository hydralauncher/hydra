mod dev;
mod layout;
mod panel;
#[cfg(windows)]
mod pointer;
mod preview;
mod renderer;
mod route;
mod surface;
mod telemetry;
mod transport;

use std::{
    cell::RefCell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Result;
use gpui::{App, Global};
use hydra_capture::screenshot_input::{OverlayPreview, set_overlay_previews_active};
use hydra_launch::overlay::{self, SessionHandle, tick_ms};

use crate::notices::host;

#[cfg(target_os = "linux")]
pub use self::renderer::{Offscreen, Readback};
use self::{layout::Layout, surface::Surface};

const ROUTE_POLL: Duration = Duration::from_millis(250);
const FRAME_INTERVAL: Duration = Duration::from_micros(16_667);
const MIN_FRAME_YIELD: Duration = Duration::from_millis(1);
const READBACK_RETRY: Duration = Duration::from_millis(2);
const ACK_TIMEOUT: Duration = Duration::from_millis(500);
const PANEL_REFRESH: Duration = Duration::from_millis(500);
const MAX_RETRY_SECONDS: u64 = 30;
const MAX_RETRY_EXPONENT: u32 = 5;
const STAGE_STEP: f32 = 0.7;
const MIN_STAGE_SCALE: f32 = 0.45;
const STAGE_HEIGHT: f32 = 1440.0;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Content {
    card: bool,
    panel: bool,
}

struct Shown {
    session: Arc<SessionHandle>,
    content: Content,
    confirm: Option<(u32, Instant)>,
    #[cfg(windows)]
    layout: Layout,
}

#[derive(Default)]
struct Controller {
    surface: Option<Surface>,
    failures: u32,
    retry_at: Option<Instant>,
    panel: Option<Arc<SessionHandle>>,
    card: Option<Arc<SessionHandle>>,
    shown: Option<Shown>,
    candidate: Option<Arc<SessionHandle>>,
    last_route: Option<Instant>,
    panel_info: Option<panel::Info>,
    last_panel: Option<Instant>,
    telemetry: telemetry::Telemetry,
    running: bool,
    stage_scale: Option<f32>,
    #[cfg(windows)]
    pointer_down: Option<bool>,
}

struct OverlayGlobal(Rc<RefCell<Controller>>);
impl Global for OverlayGlobal {}

fn controller(cx: &App) -> Option<Rc<RefCell<Controller>>> {
    cx.try_global::<OverlayGlobal>()
        .map(|global| global.0.clone())
}

fn guarded<T>(action: impl FnOnce() -> T) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(action))
        .map_err(|_| anyhow::anyhow!("the overlay panicked"))
}

pub fn start(cx: &mut App) {
    cx.set_global(OverlayGlobal(Rc::default()));
    overlay::on_sessions_change(route::sessions_changed);
    overlay::restore(crate::app::db());
    #[cfg(target_os = "linux")]
    overlay::steam_options::start(crate::app::db());
    dev::start(cx);
}

pub fn toggle() {
    crate::ui_thread::invoke(toggle_in_app);
}

fn toggle_in_app(cx: &mut App) {
    let Some(controller) = controller(cx) else {
        return;
    };
    let result = guarded(|| {
        let mut state = controller.borrow_mut();
        if state.panel.take().is_none() {
            state.last_route = None;
            state.panel = state.route();
            state.last_panel = None;
            state.telemetry = telemetry::Telemetry::default();
        }
    });
    if let Err(error) = result {
        log::error!("Overlay toggle failed: {error}");
    }
    set_overlay_previews_active(false);
    ensure_loop(cx);
}

pub fn start_card(cx: &mut App) -> bool {
    let Some(state) = controller(cx) else {
        return false;
    };
    let active = guarded(|| {
        let mut state = state.borrow_mut();
        state.card = state.route();
        state.card.is_some()
    })
    .unwrap_or(false);
    if active {
        ensure_loop(cx);
    }
    active
}

fn preview_session(cx: &App) -> Option<Arc<SessionHandle>> {
    controller(cx)?.borrow().preview_session().cloned()
}

fn preview_game_is(key: &str, cx: &App) -> bool {
    preview_session(cx).is_some_and(|session| session.key() == key)
        && route::current().is_some_and(|session| session.key() == key)
}

fn preview_in_app(which: OverlayPreview, cx: &mut App) {
    let Some(session) = preview_session(cx) else {
        return;
    };
    if route::current().is_some_and(|focused| Arc::ptr_eq(&focused, &session)) {
        preview::show(which, session.key().to_owned(), cx);
    }
}

pub fn request_preview(which: OverlayPreview) {
    crate::ui_thread::invoke(move |cx| preview_in_app(which, cx));
}

fn ensure_loop(cx: &mut App) {
    let Some(controller) = controller(cx) else {
        return;
    };
    {
        let mut state = controller.borrow_mut();
        if state.running || (state.panel.is_none() && state.card.is_none() && state.shown.is_none())
        {
            return;
        }
        state.running = true;
    }
    cx.spawn(async move |cx| {
        loop {
            let started = Instant::now();
            let next = cx.update(|cx| {
                let result = guarded(|| controller.borrow_mut().tick(cx)).and_then(|result| result);
                match result {
                    Ok(reroute) => {
                        if let Some(message) = reroute {
                            log::info!("Notification moved to its fallback: {message}");
                            host::reroute(cx);
                        }
                    }
                    Err(error) => {
                        if controller.borrow_mut().failed(cx, &error) {
                            host::reroute(cx);
                        }
                    }
                }
                set_overlay_previews_active(controller.borrow().preview_session().is_some());
                #[cfg(windows)]
                {
                    let action = controller.borrow_mut().pointer_preview();
                    if let Some(action) = action {
                        preview_in_app(action, cx);
                    }
                }
                let mut state = controller.borrow_mut();
                if state.card.is_none() && state.panel.is_none() && state.shown.is_none() {
                    state.running = false;
                    None
                } else {
                    Some(
                        state
                            .surface
                            .as_ref()
                            .and_then(|surface| surface.next_wake(started))
                            .unwrap_or_else(|| {
                                if state.shown.is_some() || state.card.is_some() {
                                    FRAME_INTERVAL
                                } else {
                                    ROUTE_POLL
                                }
                            }),
                    )
                }
            });
            let Some(interval) = next else { break };
            let wait = interval
                .saturating_sub(started.elapsed())
                .max(MIN_FRAME_YIELD);
            #[cfg(windows)]
            if interval != ROUTE_POLL && pace(wait).await {
                continue;
            }
            cx.background_executor().timer(wait).await;
        }
    })
    .detach();
}

#[cfg(windows)]
async fn pace(wait: Duration) -> bool {
    use std::sync::{OnceLock, mpsc};
    type Request = (Instant, futures::channel::oneshot::Sender<()>);
    static WORKER: OnceLock<Option<mpsc::SyncSender<Request>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (sender, receiver) = mpsc::sync_channel::<Request>(1);
        std::thread::Builder::new()
            .name("overlay-pacing".into())
            .spawn(move || {
                while let Ok((deadline, done)) = receiver.recv() {
                    std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
                    let _ = done.send(());
                }
            })
            .ok()
            .map(|_| sender)
    });
    let Some(worker) = worker else {
        return false;
    };
    let (done, received) = futures::channel::oneshot::channel();
    if worker.try_send((Instant::now() + wait, done)).is_err() {
        return false;
    }
    received.await.is_ok()
}

impl Controller {
    fn preview_session(&self) -> Option<&Arc<SessionHandle>> {
        let (Some(shown), Some(panel)) = (&self.shown, &self.panel) else {
            return None;
        };
        (shown.content.panel && shown.confirm.is_none() && Arc::ptr_eq(panel, &shown.session))
            .then_some(panel)
    }

    #[cfg(windows)]
    fn pointer_preview(&mut self) -> Option<OverlayPreview> {
        if self.preview_session().is_none() {
            self.pointer_down = None;
            return None;
        }
        let down = pointer::down();
        if self.pointer_down.replace(down) != Some(false) || !down {
            return None;
        }
        let shown = self.shown.as_ref()?;
        pointer::hit(&shown.session, shown.layout)
    }

    fn route(&mut self) -> Option<Arc<SessionHandle>> {
        let now = Instant::now();
        if self.retry_at.is_some_and(|until| now < until) {
            return None;
        }
        if self
            .last_route
            .is_none_or(|last| now.duration_since(last) >= ROUTE_POLL)
        {
            self.candidate = if cfg!(any(windows, target_os = "linux")) {
                route::current()
            } else {
                None
            };
            self.last_route = Some(now);
        }
        self.candidate.clone()
    }

    fn hide(&mut self) {
        if let Some(shown) = self.shown.take() {
            shown.session.set_visible(false);
        }
        if let Some(surface) = self.surface.as_mut() {
            surface.invalidate();
        }
    }

    fn failed(&mut self, cx: &mut App, error: &anyhow::Error) -> bool {
        self.hide();
        if let Some(surface) = self.surface.take() {
            let _ = guarded(|| surface.close(cx));
        }
        self.panel = None;
        self.failures = self.failures.saturating_add(1);
        let delay = (1 << (self.failures - 1).min(MAX_RETRY_EXPONENT)).min(MAX_RETRY_SECONDS);
        self.retry_at = Some(Instant::now() + Duration::from_secs(delay));
        log::warn!("Overlay surface failed and will retry after {delay}s: {error}");
        self.card.take().is_some()
    }

    fn tick(&mut self, cx: &mut App) -> Result<Option<String>> {
        let now = Instant::now();
        let candidate = self.route();
        let matches_route = |session: &Arc<SessionHandle>| {
            candidate
                .as_ref()
                .is_some_and(|candidate| Arc::ptr_eq(candidate, session))
        };
        let (has_card, card_content) = host::in_game_content(cx);
        if !has_card {
            self.card = None;
        }
        let stage = card_content.as_ref().is_some_and(|(_, stage, _)| *stage);
        if !stage {
            self.stage_scale = None;
        }
        if self
            .card
            .as_ref()
            .is_some_and(|session| !matches_route(session))
        {
            let session = self.card.take().unwrap();
            self.hide();
            return Ok(Some(format!(
                "the foreground or hook changed for {}",
                session.key()
            )));
        }
        if self.panel.as_ref().is_some_and(|panel| {
            !overlay::sessions()
                .iter()
                .any(|session| Arc::ptr_eq(panel, session))
        }) {
            self.panel = None;
        }
        let card = self.card.as_ref().filter(|_| card_content.is_some());
        let panel = self.panel.as_ref().filter(|session| matches_route(session));
        let Some(session) = card.or(panel).cloned() else {
            self.hide();
            return Ok(None);
        };
        let content = Content {
            card: card.is_some(),
            panel: panel.is_some(),
        };
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| !Arc::ptr_eq(&shown.session, &session))
        {
            self.hide();
        }
        let mut stalled = false;
        if let Some(shown) = self.shown.as_mut().filter(|shown| shown.content == content) {
            let slots = session.slots();
            let now_ms = tick_ms();
            if let Some((seq, sent)) = shown.confirm {
                if slots
                    .iter()
                    .any(|slot| slot.drawn_seq == seq && route::drawing(slot, now_ms))
                {
                    shown.confirm = None;
                    self.failures = 0;
                    if content.card {
                        host::presented(None, cx);
                    }
                    log::info!(
                        "Overlay {} shown in game for {} (acked seq {seq})",
                        if content.card {
                            "notification"
                        } else {
                            "panel"
                        },
                        session.key()
                    );
                } else if now.duration_since(sent) >= ACK_TIMEOUT {
                    stalled = true;
                } else {
                    return Ok(None);
                }
            } else if !slots.iter().any(|slot| route::drawing(slot, now_ms)) {
                stalled = true;
            } else if content.card {
                host::presented(None, cx);
            }
        }
        if stalled {
            self.hide();
            self.panel = None;
            log::info!("Overlay hook did not confirm drawing for {}", session.key());
            return Ok(self
                .card
                .take()
                .map(|_| format!("the hook stopped drawing for {}", session.key())));
        }
        let request = card_content
            .as_ref()
            .filter(|_| content.card)
            .map(|(position, stage, reach)| (position.as_str(), *stage, *reach));
        let stage_scale = self
            .stage_scale
            .unwrap_or((STAGE_HEIGHT / session.canvas_hint().1.max(1) as f32).min(1.0));
        let Some(layout) = Layout::new(
            session.canvas_hint(),
            request,
            content.panel,
            stage_scale,
            cx,
        ) else {
            return Ok(None);
        };
        if self.surface.is_none() {
            self.surface = Some(Surface::build(layout, cx)?);
        }
        let surface = self.surface.as_mut().unwrap();
        if let Some(seq) = surface.read(&session, Some(layout))? {
            if layout.stage && surface.slow() {
                self.stage_scale = Some((stage_scale * STAGE_STEP).max(MIN_STAGE_SCALE));
            }
            if let Some(shown) = self.shown.as_mut().filter(|shown| shown.content == content) {
                #[cfg(windows)]
                {
                    shown.layout = layout;
                }
                #[cfg(not(windows))]
                let _ = shown;
            } else {
                self.shown = Some(Shown {
                    session: session.clone(),
                    content,
                    confirm: Some((seq, now)),
                    #[cfg(windows)]
                    layout,
                });
                session.set_visible(true);
                return Ok(None);
            }
        }
        if !surface.can_draw(now) {
            return Ok(None);
        }
        let refresh = content.panel
            && self
                .last_panel
                .is_none_or(|last| now.duration_since(last) >= PANEL_REFRESH);
        if refresh {
            self.panel_info = Some(panel::Info::gather(&session, &mut self.telemetry, cx));
            self.last_panel = Some(now);
        }
        surface.draw(now, layout, self.panel_info.clone(), refresh, cx)?;
        Ok(None)
    }
}
