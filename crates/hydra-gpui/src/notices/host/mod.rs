mod pictures;
mod queue;
mod samples;
mod showcase;
mod view;
mod window;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod soft;
#[cfg(windows)]
mod windows;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Entity, Global, IntoElement,
    MouseButton, ParentElement, Render, SharedString, Styled, Window, div, px,
};
use serde_json::Value;

use super::model::{Kind, Notice, Picture, Pictures};
use super::{Click, card, sound};
use pictures::Loading;
use queue::{Entry, Queue};
use window::{Request, Surface};

pub use samples::{preview_achievement, preview_combined, preview_screenshot};
pub use view::{Geometry, Snapshot, box_origin, card_bounds};

const PICTURE_TIMEOUT: Duration = Duration::from_millis(2_000);
const PRESENT_TIMEOUT: Duration = Duration::from_secs(3);
const IN_GAME_TIMEOUT: Duration = Duration::from_secs(8);
const AWAY_REST: Duration = Duration::from_secs(2);
const QUIET_REST: Duration = Duration::from_secs(5);
const POINTER_POLL: Duration = Duration::from_millis(30);
const ANIMATION_POLL: Duration = Duration::from_millis(50);
const PLACE_POLL: Duration = Duration::from_millis(500);
const SLEPT: Duration = Duration::from_secs(5);
const SAMPLES_TIMEOUT: Duration = Duration::from_secs(6);
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const FALLBACK_REST: Duration = Duration::from_secs(4);
const FALLBACKS_KEPT: u64 = 32;
const REDUCED_FADE: f32 = 200.0;
const REDUCED_SETTLED: f32 = 300.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    Loading,
    InGame,
    Window,
    App,
}

#[derive(Clone, Copy, Default)]
struct Env {
    away: bool,
    quiet: bool,
    game: bool,
    reduced: bool,
    plain: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Surfaces {
    Native,
    Soft,
    App,
}

impl Surfaces {
    fn next(self) -> Self {
        if self == Self::Native && cfg!(target_os = "linux") {
            Self::Soft
        } else {
            Self::App
        }
    }

    fn best() -> Self {
        #[cfg(target_os = "linux")]
        if !window::native() {
            return Self::Soft;
        }
        Self::Native
    }
}

struct Run {
    id: u64,
    entry: Entry,
    loading: Loading,
    pictures: Pictures,
    route: Route,
    position: String,
    env: Env,
    layer: bool,
    surfaces: Surfaces,
    created: Instant,
    routed: Instant,
    checked: Instant,
    started: Option<Instant>,
    due: f32,
    hover: bool,
    exited: bool,
}

pub struct Host {
    queue: Queue,
    run: Option<Run>,
    env: Option<Env>,
    probing: bool,
    probe: u64,
    probe_stuck: bool,
    quiet: Option<bool>,
    rest_until: Option<Instant>,
    surface: Option<Surface>,
    held: bool,
    next_id: u64,
    test_loading: bool,
    pinned: Option<f32>,
    stepped: Instant,
    wake: UnboundedSender<()>,
}

static ACCOUNT_SESSION: AtomicU64 = AtomicU64::new(0);
static TEST_TURN: AtomicU64 = AtomicU64::new(0);

struct HostGlobal(Entity<Host>);

impl Global for HostGlobal {}

struct TestingGlobal(Entity<bool>);

impl Global for TestingGlobal {}

thread_local! {
    static CLICKS: RefCell<HashMap<u64, (Kind, Click)>> = RefCell::new(HashMap::new());
    static FAILED: RefCell<HashMap<u64, (Notice, bool)>> = RefCell::new(HashMap::new());
    static NEXT_FALLBACK: Cell<u64> = const { Cell::new(0) };
    static NEXT_CLICK: Cell<u64> = const { Cell::new(0) };
}

struct ScreenshotPresenter;

impl crate::screenshots::ToastPresenter for ScreenshotPresenter {
    fn hold(&self, _position: &str, cx: &mut App) {
        hold(cx);
    }

    fn release_warm(&self) {
        crate::ui_thread::invoke(release);
    }
}

pub fn install(cx: &mut App) {
    let (wake, mut woken) = unbounded();
    let pinned = std::env::var("HYDRA_DEV_NOTICE_PIN")
        .ok()
        .and_then(|value| value.parse().ok());
    let host = cx.new(|_| Host {
        queue: Queue::default(),
        run: None,
        env: None,
        probing: false,
        probe: 0,
        probe_stuck: false,
        quiet: None,
        rest_until: None,
        surface: None,
        held: false,
        next_id: 0,
        test_loading: false,
        pinned,
        stepped: Instant::now(),
        wake,
    });
    cx.set_global(HostGlobal(host));
    let testing = cx.new(|_| false);
    cx.set_global(TestingGlobal(testing));
    crate::screenshots::set_toast_presenter(Rc::new(ScreenshotPresenter));
    cx.spawn(async move |cx| {
        loop {
            let wait = cx.update(|cx| {
                let wait = catch_unwind(AssertUnwindSafe(|| step(cx))).unwrap_or_else(|_| {
                    log::error!(target: "hydra::notices", "the notification host panicked");
                    discard(cx);
                    None
                });
                sync_testing(cx);
                wait
            });
            match wait {
                Some(wait) => {
                    let timer = cx.background_executor().timer(wait);
                    futures::future::select(timer, woken.next()).await;
                }
                None => {
                    if woken.next().await.is_none() {
                        break;
                    }
                }
            }
            while woken.try_recv().is_ok() {}
        }
    })
    .detach();
    samples::dev_hooks(cx);
}

pub fn entity(cx: &App) -> Option<Entity<Host>> {
    cx.try_global::<HostGlobal>().map(|global| global.0.clone())
}

fn with<T>(cx: &mut App, action: impl FnOnce(&mut Host, &mut Context<Host>) -> T) -> Option<T> {
    entity(cx).map(|host| host.update(cx, action))
}

fn read<T>(cx: &App, action: impl FnOnce(&Host) -> T) -> Option<T> {
    entity(cx).map(|host| action(host.read(cx)))
}

fn kick(cx: &mut App) {
    with(cx, |host, _| {
        let _ = host.wake.unbounded_send(());
    });
}

pub fn push(notice: Notice, cx: &mut App) {
    enqueue(notice, false, cx);
}

pub fn account_session() -> u64 {
    ACCOUNT_SESSION.load(Ordering::Acquire)
}

pub fn signed_out(cx: &mut App) {
    ACCOUNT_SESSION.fetch_add(1, Ordering::AcqRel);
    TEST_TURN.fetch_add(1, Ordering::AcqRel);
    CLICKS.with_borrow_mut(|clicks| clicks.retain(|_, (kind, _)| *kind == Kind::Update));
    let shown = with(cx, |host, _| {
        host.test_loading = false;
        host.queue.keep_only(Kind::Update);
        host.run
            .as_ref()
            .is_some_and(|run| run.entry.notice.kind != Kind::Update)
    });
    if shown == Some(true) {
        discard(cx);
    }
    kick(cx);
}

fn refresh_shown(notice: &Notice, cx: &mut App) -> bool {
    let Some(group) = notice.group.clone() else {
        return false;
    };
    let shown = with(cx, |host, cx| {
        let run = host.run.as_mut()?;
        let shown = &run.entry.notice;
        if run.exited || shown.kind != Kind::Uploading || shown.group.as_ref() != Some(&group) {
            return None;
        }
        if run.started.is_some() && notice.kind != Kind::Uploading {
            return Some(false);
        }
        run.entry.notice = notice.clone();
        cx.notify();
        Some(true)
    });
    match shown.flatten() {
        Some(true) => true,
        Some(false) => {
            leave(cx);
            false
        }
        None => false,
    }
}

fn enqueue(notice: Notice, preview: bool, cx: &mut App) {
    if entity(cx).is_none() {
        fallback(notice, false);
        return;
    }
    if !preview && refresh_shown(&notice, cx) {
        kick(cx);
        return;
    }
    with(cx, |host, _| {
        host.rest_until = None;
        host.queue.push(notice, preview);
    });
    kick(cx);
}

pub fn testing(cx: &App) -> Option<Entity<bool>> {
    cx.try_global::<TestingGlobal>()
        .map(|global| global.0.clone())
}

pub fn is_testing(cx: &App) -> bool {
    testing(cx).is_some_and(|testing| *testing.read(cx))
}

fn sync_testing(cx: &mut App) {
    let on = read(cx, |host| {
        host.test_loading
            || host.queue.has_samples()
            || host
                .run
                .as_ref()
                .is_some_and(|run| run.entry.sample && !run.exited)
    })
    .unwrap_or(false);
    if let Some(testing) = testing(cx)
        && *testing.read(cx) != on
    {
        testing.update(cx, |testing, cx| {
            *testing = on;
            cx.notify();
        });
    }
}

fn clear_samples(cx: &mut App) {
    let started = with(cx, |host, _| {
        host.test_loading = false;
        host.queue.discard_samples();
        host.run
            .as_ref()
            .filter(|run| run.entry.sample && !run.exited)
            .map(|run| run.started.is_some())
    });
    match started.flatten() {
        Some(true) => leave(cx),
        Some(false) => finish(cx),
        None => {}
    }
}

fn show_samples(notices: Vec<Notice>, cx: &mut App) {
    clear_samples(cx);
    with(cx, |host, _| {
        host.rest_until = None;
        for notice in notices {
            host.queue.append_sample(notice);
        }
    });
    sync_testing(cx);
    kick(cx);
}

fn stop_test(cx: &mut App) {
    TEST_TURN.fetch_add(1, Ordering::AcqRel);
    clear_samples(cx);
    sync_testing(cx);
    kick(cx);
}

pub fn toggle_test(cx: &mut App) {
    if is_testing(cx) {
        stop_test(cx);
    } else {
        show_test(cx);
    }
}

fn show_test(cx: &mut App) {
    let turn = TEST_TURN.fetch_add(1, Ordering::AcqRel) + 1;
    with(cx, |host, _| host.test_loading = true);
    sync_testing(cx);
    let games = crate::services::achievement_samples::last_played();
    let deliver = move |games: showcase::Games, cx: &mut App| {
        if TEST_TURN
            .compare_exchange(turn, turn + 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            show_samples(showcase::notices(&games), cx);
        }
    };
    let timeout = cx.background_executor().timer(SAMPLES_TIMEOUT);
    cx.spawn(async move |cx| {
        timeout.await;
        cx.update(|cx| deliver(showcase::Games::default(), cx));
    })
    .detach();
    crate::ui_thread::spawn_local(cx, move || showcase::Games::load(games), deliver);
}

pub fn dispose(cx: &mut App) {
    TEST_TURN.fetch_add(1, Ordering::AcqRel);
    with(cx, |host, _| {
        host.queue.clear();
        host.test_loading = false;
        host.held = false;
        host.rest_until = None;
        host.env = None;
    });
    discard(cx);
    sync_testing(cx);
    kick(cx);
}

fn discard(cx: &mut App) {
    let taken = with(cx, |host, cx| {
        cx.notify();
        (host.run.take(), host.surface.take())
    });
    let Some((run, surface)) = taken else { return };
    if let Some(surface) = surface {
        close(surface, cx);
    }
    if let Some(run) = run {
        pictures::drop_all(run.pictures, cx);
    }
}

fn close(surface: Surface, cx: &mut App) {
    let _ = surface
        .handle
        .update(cx, |_, window, _| card::release(window));
    surface.close(cx);
}

pub fn hold(cx: &mut App) {
    with(cx, |host, _| host.held = true);
    let idle = read(cx, |host| host.surface.is_none()).unwrap_or(false);
    if cfg!(windows) && idle {
        let position = position();
        let request = Request {
            position: &position,
            layer: false,
            full: false,
            reach: 0.0,
            soft: false,
        };
        let surface = entity(cx)
            .zip(window::spec(request, cx))
            .and_then(|(host, spec)| {
                window::open(spec, host, cx)
                    .map_err(
                        |error| log::error!(target: "hydra::notices", "held window: {error:#}"),
                    )
                    .ok()
            });
        if let Some(surface) = surface {
            surface.set_visible(false, cx);
            with(cx, |host, _| host.surface = Some(surface));
        }
    }
    kick(cx);
}

pub fn release(cx: &mut App) {
    with(cx, |host, _| host.held = false);
    kick(cx);
}

fn position() -> String {
    std::env::var("HYDRA_DEV_NOTICE_POSITION")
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

fn forced_route() -> Option<String> {
    std::env::var("HYDRA_DEV_NOTICE_HOST").ok()
}

fn fallback(notice: Notice, sample: bool) {
    let (title, body) = match &notice.headline {
        Some(headline) => (headline.title.clone(), notice.lines.title.clone()),
        None => (notice.lines.title.clone(), notice.lines.body.clone()),
    };
    let picture = notice
        .picture
        .as_ref()
        .or_else(|| notice.fan.first())
        .and_then(|picture| match picture {
            Picture::Url(url) => Some(url.clone()),
            Picture::File(path) => Some(format!("local:{}", path.display())),
            Picture::Embedded(_) | Picture::Tile { .. } => None,
        });
    let kind = notice.kind;
    let on_click = notice.on_click.clone().map(|click| {
        let id = NEXT_CLICK.with(|next| {
            next.set(next.get() + 1);
            next.get()
        });
        CLICKS.with_borrow_mut(|clicks| {
            clicks.retain(|old, _| *old + 32 > id);
            clicks.insert(id, (kind, click));
        });
        Arc::new(move || {
            crate::ui_thread::invoke(move |cx| {
                if let Some((_, click)) = CLICKS.with_borrow_mut(|clicks| clicks.remove(&id)) {
                    click(cx);
                }
            });
        }) as Arc<dyn Fn() + Send + Sync>
    });
    if !notice.silent {
        sound::play(&notice);
    }
    let id = NEXT_FALLBACK.with(|next| {
        next.set(next.get() + 1);
        next.get()
    });
    FAILED.with_borrow_mut(|failed| {
        failed.retain(|old, _| *old + FALLBACKS_KEPT > id);
        failed.insert(id, (notice, sample));
    });
    let session = account_session();
    let on_error = move || {
        crate::ui_thread::invoke(move |cx| {
            let Some((mut notice, sample)) = FAILED.with_borrow_mut(|failed| failed.remove(&id))
            else {
                return;
            };
            if account_session() != session {
                return;
            }
            notice.silent = true;
            with(cx, |host, _| host.queue.push_in_app(notice, sample));
            kick(cx);
        });
    };
    crate::services::notify::system(
        title.to_string(),
        body.to_string(),
        picture,
        on_click,
        on_error,
    );
}

fn probe(cx: &mut App) {
    let Some((id, stuck, quiet)) = with(cx, |host, _| {
        host.probing = true;
        host.probe += 1;
        (host.probe, host.probe_stuck, host.quiet)
    }) else {
        return;
    };
    let unknown = Env {
        quiet: quiet.unwrap_or(true),
        reduced: crate::theme::system_reduced_motion(),
        plain: crate::theme::software_rendering(),
        ..Default::default()
    };
    if stuck {
        probed(id, unknown, cx);
        return;
    }
    let heard = Arc::new(OnceLock::new());
    let hears = heard.clone();
    let spawned = std::thread::Builder::new()
        .name("notice-probe".into())
        .spawn(move || {
            let env =
                catch_unwind(AssertUnwindSafe(|| environment(unknown, &hears))).unwrap_or(unknown);
            crate::ui_thread::invoke(move |cx| {
                with(cx, |host, _| {
                    host.probe_stuck = false;
                    host.quiet = hears.get().copied().or(host.quiet);
                });
                probed(id, env, cx);
            });
        });
    if spawned.is_err() {
        probed(id, unknown, cx);
        return;
    }
    let timeout = cx.background_executor().timer(PROBE_TIMEOUT);
    cx.spawn(async move |cx| {
        timeout.await;
        cx.update(|cx| {
            let late = with(cx, |host, _| {
                let late = host.probing && host.probe == id;
                host.probe_stuck |= late;
                host.quiet = heard.get().copied().or(host.quiet);
                late
            });
            if late == Some(true) {
                log::warn!(target: "hydra::notices", "the desktop didn't answer in time");
                let quiet = heard.get().copied().unwrap_or(unknown.quiet);
                probed(id, Env { quiet, ..unknown }, cx);
            }
        });
    })
    .detach();
}

fn probed(id: u64, env: Env, cx: &mut App) {
    with(cx, |host, _| {
        if host.probing && host.probe == id {
            host.probing = false;
            host.env = Some(env);
        }
    });
    kick(cx);
}

#[cfg(any(windows, target_os = "linux"))]
fn environment(known: Env, heard: &OnceLock<bool>) -> Env {
    #[cfg(target_os = "linux")]
    use linux as platform;
    #[cfg(windows)]
    use windows as platform;
    let playing = crate::screenshots::game_in_foreground();
    let quiet = !playing && platform::quiet();
    let _ = heard.set(quiet);
    #[cfg(target_os = "linux")]
    let known = Env {
        reduced: known.reduced || linux::reduced_motion(),
        plain: known.plain || !linux::composited(),
        ..known
    };
    Env {
        away: platform::away(),
        quiet,
        game: playing || platform::fullscreen_app(),
        ..known
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn environment(known: Env, _: &OnceLock<bool>) -> Env {
    Env {
        quiet: false,
        ..known
    }
}

fn step(cx: &mut App) -> Option<Duration> {
    let now = Instant::now();
    let slept = with(cx, |host, _| {
        let gap = now.duration_since(host.stepped);
        host.stepped = now;
        gap > SLEPT
    })?;
    let route = read(cx, |host| host.run.as_ref().map(|run| run.route))?;
    match route {
        None => next(now, cx),
        Some(Route::Loading) => {
            let (ready, deadline) = read(cx, |host| {
                let run = host.run.as_ref()?;
                let deadline = run.created + PICTURE_TIMEOUT;
                Some((run.loading.pending == 0 || now >= deadline, deadline))
            })??;
            if !ready {
                return Some(deadline - now);
            }
            start(cx);
            Some(Duration::ZERO)
        }
        Some(_) => tick(now, slept, cx),
    }
}

fn next(now: Instant, cx: &mut App) -> Option<Duration> {
    let (empty, held, probing, rest) = read(cx, |host| {
        (
            host.queue.is_empty(),
            host.held,
            host.probing,
            host.rest_until,
        )
    })?;
    if empty {
        if !held && let Some(surface) = with(cx, |host, _| host.surface.take())? {
            close(surface, cx);
        }
        with(cx, |host, _| host.env = None);
        return None;
    }
    if let Some(until) = rest
        && now < until
    {
        return Some(until - now);
    }
    if with(cx, |host, _| {
        host.queue.expire();
        host.queue.is_empty()
    })? {
        return Some(Duration::ZERO);
    }
    let Some(env) = with(cx, |host, _| host.env.take())? else {
        if !probing {
            probe(cx);
        }
        return None;
    };
    let testing = with(cx, |host, _| host.queue.has_samples())?;
    if env.away && !testing {
        with(cx, |host, _| host.rest_until = Some(now + AWAY_REST));
        return Some(AWAY_REST);
    }
    let app_visible = crate::shell::main_window_active(cx);
    let Some(entry) = with(cx, |host, _| host.queue.take(env.quiet, app_visible))? else {
        with(cx, |host, _| host.rest_until = Some(now + QUIET_REST));
        if !held && let Some(surface) = with(cx, |host, _| host.surface.take())? {
            close(surface, cx);
        }
        return Some(QUIET_REST);
    };
    let id = with(cx, |host, _| {
        host.next_id += 1;
        host.next_id
    })?;
    let env = Env {
        reduced: env.reduced || env.plain && card::stage_span(&entry.notice).is_some(),
        ..env
    };
    let loading = pictures::load(&entry.notice, move |slot, image, cx| {
        let taken = with(cx, |host, _| match host.run.as_mut() {
            Some(run) if run.id == id && run.route == Route::Loading => {
                run.loading.set(slot, image);
                true
            }
            _ => false,
        });
        if taken == Some(true) {
            kick(cx);
        }
    });
    with(cx, |host, _| {
        host.run = Some(Run {
            id,
            entry,
            loading,
            pictures: Pictures::default(),
            route: Route::Loading,
            position: position(),
            env,
            layer: env.game,
            surfaces: Surfaces::Native,
            created: now,
            routed: now,
            checked: now,
            started: None,
            due: 0.0,
            hover: false,
            exited: false,
        });
    });
    Some(Duration::ZERO)
}

fn start(cx: &mut App) {
    let Some(Some((preview, in_app))) = with(cx, |host, cx| {
        let run = host.run.as_mut()?;
        run.pictures = run.loading.finish();
        run.routed = Instant::now();
        run.route = if run.entry.in_app {
            Route::App
        } else {
            Route::InGame
        };
        cx.notify();
        Some((run.entry.preview, run.entry.in_app))
    }) else {
        return;
    };
    if in_app {
        return;
    }
    let forced = forced_route();
    let desktop = matches!(forced.as_deref(), Some("layer" | "desktop"));
    if !desktop && crate::game_overlay::start_card(cx) {
        with(cx, |_, cx| cx.notify());
        return;
    }
    if preview {
        finish(cx);
        return;
    }
    with(cx, |host, _| {
        if let Some(run) = host.run.as_mut() {
            run.layer = match forced.as_deref() {
                Some("layer") => true,
                Some("desktop") => false,
                _ => run.env.game,
            };
        }
    });
    open_or_fall_back(cx);
}

fn open_or_fall_back(cx: &mut App) {
    let best = Surfaces::best();
    with(cx, |host, _| {
        if let Some(run) = host.run.as_mut() {
            run.surfaces = run.surfaces.max(best);
        }
    });
    while let Some(Some(surfaces)) = read(cx, |host| host.run.as_ref().map(|run| run.surfaces))
        && surfaces != Surfaces::App
    {
        if open(cx) {
            return;
        }
        step_down(cx);
    }
    if let Some(Some(surface)) = with(cx, |host, _| host.surface.take()) {
        close(surface, cx);
    }
    let shown_in_app = read(cx, |host| {
        host.run.as_ref().is_some_and(|run| run.route == Route::App)
    }) == Some(true);
    if !shown_in_app && !cfg!(target_os = "macos") && crate::shell::main_window_active(cx) {
        with(cx, |host, cx| {
            if let Some(run) = host.run.as_mut() {
                run.route = Route::App;
                run.routed = Instant::now();
            }
            cx.notify();
        });
        return;
    }
    let taken = with(cx, |host, cx| {
        cx.notify();
        host.run.take()
    });
    if let Some(run) = taken.flatten() {
        pictures::drop_all(run.pictures, cx);
        if run.started.is_none() && run.entry.in_app {
            with(cx, |host, _| {
                host.rest_until = Some(Instant::now() + FALLBACK_REST);
                host.queue.put_back(run.entry);
            });
        } else if run.started.is_none() {
            log::info!(target: "hydra::notices", "{:?} handed to the system", run.entry.notice.kind);
            if run.entry.sample {
                with(cx, |host, _| {
                    host.rest_until = Some(Instant::now() + FALLBACK_REST);
                });
            }
            fallback(run.entry.notice, run.entry.sample);
        }
    }
    kick(cx);
}

fn step_down(cx: &mut App) {
    with(cx, |host, _| {
        if let Some(run) = host.run.as_mut() {
            run.surfaces = run.surfaces.next();
        }
    });
}

fn unseen(cx: &mut App) {
    let seen = read(cx, |host| {
        host.run
            .as_ref()
            .map(|run| (run.entry.notice.kind, run.route, run.surfaces))
    });
    log::warn!(target: "hydra::notices", "never drawn: {:?}", seen.flatten());
    if let Some(Some(surface)) = with(cx, |host, _| host.surface.take()) {
        close(surface, cx);
    }
    step_down(cx);
    open_or_fall_back(cx);
}

fn wanted(cx: &mut App) -> Option<window::Spec> {
    let (position, layer, full, reach, soft) = read(cx, |host| {
        let run = host.run.as_ref()?;
        let full = card::stage_span(&run.entry.notice).is_some();
        let reach = card::climb_reach(&run.entry.notice);
        let soft = run.surfaces == Surfaces::Soft;
        Some((run.position.clone(), run.layer, full, reach, soft))
    })??;
    window::spec(
        Request {
            position: &position,
            layer,
            full,
            reach,
            soft,
        },
        cx,
    )
}

fn open(cx: &mut App) -> bool {
    let Some(host) = entity(cx) else {
        return false;
    };
    let Some(spec) = wanted(cx) else {
        return false;
    };
    let previous = host.update(cx, |host, _| host.surface.take());
    let reused = previous.and_then(|mut surface| {
        if surface.alive(cx) && surface.place(spec, cx) {
            surface.set_visible(true, cx);
            Some(surface)
        } else {
            close(surface, cx);
            None
        }
    });
    let surface = match reused {
        Some(surface) => surface,
        None => match window::open(spec, host.clone(), cx) {
            Ok(surface) => surface,
            Err(error) => {
                log::error!(target: "hydra::notices", "the notification window failed: {error:#}");
                return false;
            }
        },
    };
    host.update(cx, |host, cx| {
        host.surface = Some(surface);
        if let Some(run) = host.run.as_mut() {
            run.route = Route::Window;
            run.routed = Instant::now();
            run.checked = run.routed;
        }
        cx.notify();
    });
    true
}

fn finish(cx: &mut App) {
    let taken = with(cx, |host, cx| {
        cx.notify();
        let run = host.run.take();
        let spare = (cfg!(target_os = "linux") || host.queue.is_empty() && !host.held)
            .then(|| host.surface.take())
            .flatten();
        (run, spare, host.surface)
    });
    let Some((run, spare, kept)) = taken else {
        return;
    };
    if let Some(surface) = spare {
        close(surface, cx);
    }
    if let Some(surface) = kept {
        surface.set_visible(false, cx);
    }
    if let Some(run) = run {
        pictures::drop_all(run.pictures, cx);
    }
    kick(cx);
}

pub fn fail(id: u64, cx: &mut App) {
    cx.defer(move |cx| {
        if read(cx, |host| host.run.as_ref().is_some_and(|run| run.id == id)) == Some(true) {
            finish(cx);
        }
    });
}

pub fn presented(id: Option<u64>, cx: &mut App) {
    let notice = with(cx, |host, cx| {
        let run = host.run.as_mut()?;
        let meant = match id {
            Some(id) => run.id == id,
            None => run.route == Route::InGame,
        };
        if !meant || run.started.is_some() {
            return None;
        }
        run.started = Some(Instant::now());
        cx.notify();
        log::info!(target: "hydra::notices", "{:?} shown ({:?}, {:?}, reduced {}, plain {})", run.entry.notice.kind, run.route, run.surfaces, run.env.reduced, run.env.plain);
        Some(run.entry.notice.clone())
    });
    let Some(Some(notice)) = notice else { return };
    if !notice.silent {
        sound::play(&notice);
    }
    kick(cx);
}

fn leave(cx: &mut App) {
    let notice = with(cx, |host, cx| {
        let run = host.run.as_mut()?;
        let hold = Duration::from_secs_f32(card::timing(&run.entry.notice).hold / 1000.0);
        let now = Instant::now();
        if let Some(started) = run.started
            && now.duration_since(started) < hold
        {
            run.started = now.checked_sub(hold);
        }
        run.hover = false;
        run.exited = true;
        cx.notify();
        Some(run.entry.notice.clone())
    });
    if let Some(Some(notice)) = notice
        && !notice.silent
    {
        sound::play_exit(&notice);
    }
    kick(cx);
}

pub fn pointer_released(button: MouseButton, cx: &mut App) {
    let clicked = read(cx, |host| {
        let run = host.run.as_ref()?;
        (run.route == Route::Window && !run.layer && run.started.is_some() && !run.exited)
            .then(|| run.entry.notice.on_click.clone())
    });
    let Some(Some(on_click)) = clicked else {
        return;
    };
    match button {
        MouseButton::Left => {
            if let Some(on_click) = on_click {
                cx.defer(move |cx| on_click(cx));
            }
        }
        MouseButton::Right | MouseButton::Middle => {}
        _ => return,
    }
    leave(cx);
}

fn elapsed(host: &Host, run: &Run) -> f32 {
    if let Some(pinned) = host.pinned {
        return pinned;
    }
    let elapsed = run
        .started
        .map_or(0.0, |started| started.elapsed().as_secs_f32() * 1000.0);
    if run.hover {
        elapsed.min(card::timing(&run.entry.notice).hold)
    } else {
        elapsed
    }
}

fn tick(now: Instant, slept: bool, cx: &mut App) -> Option<Duration> {
    let (route, started, routed, checked, layer, alive) = read(cx, |host| {
        let run = host.run.as_ref()?;
        Some((
            run.route,
            run.started,
            run.routed,
            run.checked,
            run.layer,
            host.surface,
        ))
    })??;
    if slept && started.is_some() {
        with(cx, |host, _| {
            if let Some(run) = host.run.as_mut() {
                run.started = Some(now);
                run.exited = false;
            }
        });
    }
    if started.is_none() {
        let waited = now.duration_since(routed);
        match route {
            Route::InGame if waited >= IN_GAME_TIMEOUT => {
                reroute(cx);
                return Some(Duration::ZERO);
            }
            Route::InGame => return Some(IN_GAME_TIMEOUT - waited),
            _ if waited >= PRESENT_TIMEOUT => {
                if read(cx, |host| host.pinned.is_some())? {
                    let id = run_id(cx);
                    presented(id, cx);
                } else {
                    unseen(cx);
                    return Some(Duration::ZERO);
                }
            }
            _ => return Some(PRESENT_TIMEOUT - waited),
        }
    }
    let mut interactive = false;
    if route == Route::Window {
        let Some(surface) = alive.filter(|surface| surface.alive(cx)) else {
            with(cx, |host, _| host.surface = None);
            if started.is_none() {
                step_down(cx);
            }
            open_or_fall_back(cx);
            return Some(Duration::ZERO);
        };
        if now.duration_since(checked) >= PLACE_POLL {
            with(cx, |host, _| {
                if let Some(run) = host.run.as_mut() {
                    run.checked = now;
                }
            });
            #[cfg(windows)]
            if windows::away()
                && !read(cx, |host| {
                    host.run.as_ref().is_some_and(|run| run.entry.sample)
                })?
            {
                put_back(cx);
                return Some(AWAY_REST);
            }
            if wanted(cx).is_some_and(|spec| spec != surface.spec) {
                open(cx);
            }
        }
        interactive = !layer;
    }
    let hovered = interactive && hovered(cx);
    let (notice, t, exited, reduced, pinned) = with(cx, |host, cx| {
        let pinned = host.pinned.is_some();
        let run = host.run.as_mut()?;
        let timing = card::timing(&run.entry.notice);
        if run.hover != hovered {
            run.hover = hovered;
            cx.notify();
        }
        if let Some(started) = run.started
            && run.hover
            && now.duration_since(started).as_secs_f32() * 1000.0 > timing.hold
        {
            run.started = now.checked_sub(Duration::from_secs_f32(timing.hold / 1000.0));
        }
        let notice = run.entry.notice.clone();
        let exited = run.exited;
        let reduced = run.env.reduced;
        let t = elapsed(host, host.run.as_ref()?);
        Some((notice, t, exited, reduced, pinned))
    })??;
    let timing = card::timing(&notice);
    if !exited && !hovered && !pinned && t >= timing.hold {
        with(cx, |host, _| {
            if let Some(run) = host.run.as_mut() {
                run.exited = true;
            }
        });
        if !notice.silent {
            sound::play_exit(&notice);
        }
    }
    let total = if reduced {
        timing.hold + REDUCED_FADE
    } else {
        timing.total()
    };
    if !pinned && !hovered && t >= total {
        finish(cx);
        return Some(Duration::ZERO);
    }
    let change = if reduced {
        if t < REDUCED_FADE {
            t
        } else if t < timing.hold {
            timing.hold
        } else {
            t
        }
    } else {
        card::next_change(&notice, t)
    };
    let animating = change <= t + 1.0;
    with(cx, |host, cx| {
        if let Some(run) = host.run.as_mut() {
            let due = t >= run.due;
            run.due = if animating { t } else { change };
            if due && !(run.hover && t >= timing.hold) {
                cx.notify();
            }
        }
    });
    let mut until = if pinned || (hovered && t >= timing.hold) {
        PLACE_POLL.as_secs_f32() * 1000.0
    } else {
        let mut until = if animating {
            ANIMATION_POLL.as_secs_f32() * 1000.0
        } else {
            change - t
        };
        let stage = card::stage_span(&notice);
        for edge in [
            Some(timing.hold),
            Some(total),
            stage.map(|s| s.0),
            stage.map(|s| s.1),
        ] {
            if let Some(edge) = edge
                && edge > t
            {
                until = until.min(edge - t);
            }
        }
        until.max(1.0)
    };
    until = until.min(PLACE_POLL.as_secs_f32() * 1000.0);
    if interactive {
        until = until.min(POINTER_POLL.as_secs_f32() * 1000.0);
    }
    Some(Duration::from_secs_f32(until / 1000.0))
}

fn run_id(cx: &App) -> Option<u64> {
    read(cx, |host| host.run.as_ref().map(|run| run.id)).flatten()
}

fn hovered(cx: &mut App) -> bool {
    let card = read(cx, |host| {
        let run = host.run.as_ref()?;
        let surface = host.surface?;
        let geometry = match surface.spec.frame {
            view::Frame::Fixed(geometry) => geometry,
            view::Frame::Anchored {
                full,
                screen,
                reach,
            } => view::geometry(&run.position, screen, full, reach),
        };
        let rect = view::card_rect(&run.entry.notice, &run.position, &geometry);
        Some((surface, (!run.exited).then_some(rect)))
    });
    let Some(Some((surface, rect))) = card else {
        return false;
    };
    surface.hovered(rect, cx)
}

#[cfg(windows)]
fn put_back(cx: &mut App) {
    let taken = with(cx, |host, cx| {
        cx.notify();
        host.rest_until = Some(Instant::now() + AWAY_REST);
        let run = host.run.take()?;
        host.queue.put_back(run.entry);
        Some((run.pictures, host.surface))
    });
    if let Some(Some((pictures, surface))) = taken {
        if let Some(surface) = surface {
            surface.set_visible(false, cx);
        }
        pictures::drop_all(pictures, cx);
    }
}

pub fn reroute(cx: &mut App) {
    let Some(Some(preview)) = with(cx, |host, _| {
        host.queue.discard_previews();
        let run = host.run.as_mut()?;
        (run.route == Route::InGame).then_some(run.entry.preview)
    }) else {
        return;
    };
    if preview {
        finish(cx);
        return;
    }
    #[cfg(windows)]
    let fullscreen = windows::fullscreen_app();
    #[cfg(target_os = "linux")]
    let fullscreen = linux::fullscreen_app();
    #[cfg(not(any(windows, target_os = "linux")))]
    let fullscreen = false;
    with(cx, |host, _| {
        if let Some(run) = host.run.as_mut() {
            run.layer = fullscreen;
        }
    });
    open_or_fall_back(cx);
    kick(cx);
}

impl Host {
    pub fn snapshot(&self, route: Route) -> Option<Snapshot> {
        let run = self.run.as_ref().filter(|run| run.route == route)?;
        let timing = card::timing(&run.entry.notice);
        let elapsed = elapsed(self, run);
        let pinned = self.pinned.is_some();
        let resting = run.hover && elapsed >= timing.hold;
        let (t, opacity, animating) = if run.env.reduced {
            let fade_in = (elapsed / REDUCED_FADE).clamp(0.0, 1.0);
            let fade_out = 1.0 - ((elapsed - timing.hold) / REDUCED_FADE).clamp(0.0, 1.0);
            (
                (timing.hold - REDUCED_SETTLED).max(0.0),
                if pinned { 1.0 } else { fade_in * fade_out },
                elapsed < REDUCED_FADE || elapsed > timing.hold,
            )
        } else {
            (
                elapsed,
                1.0,
                card::next_change(&run.entry.notice, elapsed) <= elapsed + 1.0,
            )
        };
        Some(Snapshot {
            id: run.id,
            notice: run.entry.notice.clone(),
            pictures: run.pictures.clone(),
            position: run.position.clone(),
            t,
            opacity,
            animating: animating && !pinned && !resting && run.started.is_some(),
            waiting: run.started.is_none() && !pinned,
            interactive: !run.layer && !run.exited,
        })
    }

    fn frame(&self) -> Option<view::Frame> {
        self.surface.map(|surface| surface.spec.frame)
    }
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(snapshot) = self.snapshot(Route::App) else {
            return div().into_any_element();
        };
        if snapshot.waiting {
            let id = snapshot.id;
            window.on_next_frame(move |_, cx| presented(Some(id), cx));
        }
        if snapshot.animating {
            window.request_animation_frame();
        }
        let size = window.viewport_size();
        let geometry = view::geometry(
            &snapshot.position,
            (f32::from(size.width), f32::from(size.height)),
            true,
            0.0,
        );
        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .child(view::layers(&snapshot, &geometry, window, cx))
            .into_any_element()
    }
}

pub fn window_handle(cx: &App) -> Option<AnyWindowHandle> {
    read(cx, |host| host.surface.map(|surface| surface.handle)).flatten()
}

pub fn in_game_content(cx: &App) -> (bool, Option<(String, bool, f32)>) {
    let snapshot = read(cx, |host| host.snapshot(Route::InGame)).flatten();
    (
        snapshot.is_some(),
        snapshot.map(|s| {
            let stage = view::stage_active(&s.notice, s.t);
            let reach = card::climb_reach(&s.notice);
            (s.position, stage, reach)
        }),
    )
}

pub fn in_game_animating(cx: &App) -> bool {
    read(cx, |host| host.snapshot(Route::InGame))
        .flatten()
        .is_some_and(|s| s.animating || s.waiting)
}

pub fn in_game_stage(
    geometry: &Geometry,
    window: &mut Window,
    cx: &mut App,
) -> Option<(AnyElement, f32)> {
    let snapshot = read(cx, |host| host.snapshot(Route::InGame)).flatten()?;
    let stage = view::stage(&snapshot, geometry, window, cx)?;
    Some((stage, snapshot.opacity))
}

pub fn in_game_card(
    geometry: &Geometry,
    window: &mut Window,
    cx: &mut App,
) -> Option<(AnyElement, f32)> {
    let snapshot = read(cx, |host| host.snapshot(Route::InGame)).flatten()?;
    let card = view::card_box(&snapshot, geometry, window, cx)?;
    Some((card, snapshot.opacity))
}

pub fn in_game_status(cx: &App) -> (Option<(SharedString, bool)>, usize) {
    read(cx, |host| {
        let active = host
            .run
            .as_ref()
            .filter(|run| run.route == Route::InGame)
            .map(|run| (run.entry.notice.lines.title.clone(), run.entry.preview));
        (active, host.queue.len())
    })
    .unwrap_or((None, 0))
}
