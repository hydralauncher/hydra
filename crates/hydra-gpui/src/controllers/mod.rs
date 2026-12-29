//! The controllers, app-wide: one `hydra_gamepad` hub shared by Big Picture,
//! the desktop offer to open it (`offer`) and the Guide button. `rules`
//! decides; this module asks the system what is in front and acts.
//!
//! The hub starts when something first needs it and is read no closer than
//! that needs (`rules::pace`). With both settings off, or while a game runs,
//! the controllers are closed.

pub mod dev;
pub mod offer;
mod rules;

use std::cell::RefCell;
use std::time::Duration;

use gpui::{App, Window};
use hydra_core::big_picture::{BigPicturePreferences, OnControllerConnect};
use hydra_gamepad::{GamepadHub, Pace};

use crate::big_picture;
use rules::{BigPicture, ConnectAction, GuideAction, Hydra, MainWindow, Press, Situation, Tracker};

pub use rules::Settings;

/// How soon a waiting offer looks again.
const RETRY: Duration = Duration::from_millis(500);

#[derive(Default)]
struct State {
    hub: Option<GamepadHub>,
    tracker: Tracker,
    settings: Option<Settings>,
    /// What was in front as Guide went down.
    pressed: Option<Situation>,
    /// Ends the previous timer when dropped.
    settle: Option<gpui::Task<()>>,
    stopped: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|state| f(&mut state.borrow_mut()))
}

/// The hub, while it exists.
pub fn with_hub<R>(f: impl FnOnce(&GamepadHub) -> R) -> Option<R> {
    with(|state| state.hub.as_ref().map(f))
}

pub fn install(cx: &mut App) {
    // the sampler stops before the app quits (not in the thread-local
    // teardown at exit)
    cx.on_app_quit(|_| {
        let hub = with(|state| {
            state.stopped = true;
            state.hub.take()
        });
        drop(hub);
        async {}
    })
    .detach();
    refresh(cx);
}

/// The main window: the offer goes when it leaves the front.
pub fn watch_main(window: &mut Window, cx: &mut App) {
    if let Some(offer) = offer::entity(cx) {
        offer.update(cx, |_, cx| {
            cx.observe_window_activation(window, |_, _, cx| offer::check(cx))
                .detach();
        });
    }
}

pub fn settings() -> Settings {
    with(|state| state.settings).unwrap_or_else(read_settings)
}

fn read_settings() -> Settings {
    BigPicturePreferences::load(&crate::app::db()).into()
}

pub fn on_preferences_updated(cx: &mut App) {
    with(|state| state.settings = Some(read_settings()));
    refresh(cx);
    offer::check(cx);
}

/// Reads the controllers as closely as the app now needs: call when Big
/// Picture or the offer opens or closes, a game starts or ends, or a setting
/// changes.
pub fn refresh(cx: &mut App) {
    let settings = settings();
    let drives = big_picture::is_open() || offer::is_open(cx);
    let pace = rules::pace(settings, drives, crate::services::games::any_running());
    let start = with(|state| {
        state.settings = Some(settings);
        if state.stopped {
            return false;
        }
        match &state.hub {
            Some(hub) => hub.set_pace(pace),
            None => return pace != Pace::Off,
        }
        false
    });
    if start {
        let hub = dev::hub(pace).unwrap_or_else(|| GamepadHub::start(pace));
        hub.set_waker(|| crate::ui_thread::invoke(wake));
        with(|state| state.hub = Some(hub));
    } else if drives {
        // the new reader wants the current sample
        with_hub(GamepadHub::wake);
    }
}

/// The hub has something to read.
fn wake(cx: &mut App) {
    let events = with_hub(GamepadHub::take_events).unwrap_or_default();
    let every_time = settings().on_connect == OnControllerConnect::Open;
    with(|state| state.tracker.every_time = every_time);
    for event in &events {
        match with(|state| state.tracker.on_event(event)) {
            Press::None => {}
            Press::Down => {
                let situation = settings().guide.then(|| situation(cx));
                with(|state| state.pressed = situation);
            }
            Press::Tap => guide_pressed(cx),
        }
    }
    if !events.is_empty() {
        offer::check(cx);
        if big_picture::is_open() {
            with(|state| state.tracker.know_connected());
        }
        wait_to_settle(cx);
    }
    big_picture::nav::gamepad::pump(cx);
    offer::pump(cx);
}

/// Big Picture opened: its controllers need no offer any more.
pub fn big_picture_opened(cx: &mut App) {
    with(|state| state.tracker.know_connected());
    offer::check(cx);
    refresh(cx);
}

fn situation(cx: &mut App) -> Situation {
    let big_picture = match big_picture::window() {
        None => BigPicture::Closed,
        Some(window) if cx.active_window() == Some(window) => BigPicture::InFront,
        Some(_) => BigPicture::Behind,
    };
    let hydra = if cx.active_window().is_some() {
        Hydra::InFront
    } else if crate::services::main_window::in_tray_for().is_some() {
        Hydra::Tray
    } else if crate::shell::main_window(cx).is_some_and(|window| {
        window
            .update(cx, |_, window, _| {
                crate::services::main_window::is_minimized(window)
            })
            .unwrap_or(false)
    }) {
        Hydra::Minimized
    } else {
        Hydra::Behind
    };
    let situation = Situation {
        hydra,
        big_picture,
        game: crate::services::games::running_or_starting(),
        full_screen: hydra_capture::foreground::foreground_fills_screen(),
        steam: false,
    };
    dev::situation(situation)
}

fn guide_pressed(cx: &mut App) {
    let Some(mut pressed) = with(|state| state.pressed.take()) else {
        return;
    };
    if pressed.steam_matters(settings()) {
        crate::ui_thread::spawn("steam-running", steam_runs, move |steam, cx| {
            pressed.steam = steam;
            act(pressed, cx);
        });
    } else {
        act(pressed, cx);
    }
}

fn act(pressed: Situation, cx: &mut App) {
    // a game or Big Picture may have opened since the press
    let now = situation(cx);
    let situation = Situation {
        game: pressed.game || now.game,
        big_picture: now.big_picture,
        ..pressed
    };
    let action = rules::guide(settings(), &situation);
    log::info!("[Controllers] Guide button: {action:?} ({situation:?})");
    match action {
        GuideAction::Nothing => {}
        GuideAction::OpenBigPicture => {
            crate::services::analytics::pressed("big_picture_open");
            big_picture::open(cx);
        }
        // a test window never takes the focus
        GuideAction::RaiseBigPicture if big_picture::dev::hidden() => {}
        GuideAction::RaiseBigPicture => big_picture::open(cx),
    }
}

/// Steam runs, by its processes' names (its files are never read for this).
fn steam_runs() -> bool {
    dev::steam().unwrap_or_else(|| {
        hydra_capture::processes::list().iter().any(|process| {
            ["steam.exe", "steam"].contains(&process.name.to_ascii_lowercase().as_str())
        })
    })
}

/// Asks about the new controllers once they have settled.
fn wait_to_settle(cx: &mut App) {
    let wait = with(|state| {
        let at = state.tracker.settles_at()?;
        let now = state.hub.as_ref()?.now_ms();
        Some(Duration::from_millis(at.saturating_sub(now)))
    });
    let task = wait.map(|wait| settle_after(wait, cx));
    with(|state| state.settle = task);
}

fn settle_after(wait: Duration, cx: &mut App) -> gpui::Task<()> {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(settled);
    })
}

fn settled(cx: &mut App) {
    if with(|state| state.tracker.settles_at()).is_none() {
        return;
    }
    let action = if offer::is_open(cx) {
        ConnectAction::Known
    } else {
        rules::connected(settings(), &main_window(cx))
    };
    with(|state| state.tracker.answered(action));
    match action {
        ConnectAction::Nothing | ConnectAction::Known => {}
        ConnectAction::Wait => {
            let retry = settle_after(RETRY, cx);
            // not from inside the task that runs now
            cx.defer(move |_| with(|state| state.settle = Some(retry)));
        }
        ConnectAction::Offer => offer::open(cx),
        ConnectAction::OpenBigPicture => big_picture::open(cx),
    }
}

fn main_window(cx: &mut App) -> MainWindow {
    let (in_front, busy) = crate::shell::main_window(cx)
        .and_then(|window| {
            window
                .update(cx, |_, window, cx| {
                    (
                        window.is_window_active(),
                        crate::components::focus::keys_taken(window, cx),
                    )
                })
                .ok()
        })
        .unwrap_or_default();
    dev::main_window(MainWindow {
        in_front,
        big_picture_open: big_picture::is_open(),
        game: crate::services::games::running_or_starting(),
        busy,
    })
}

/// The PlayStation name fits the connected controller better.
pub fn is_playstation() -> bool {
    with(|state| {
        state.tracker.newest().is_some_and(|id| {
            hydra_gamepad::gamepad_layout(id, hydra_gamepad::backend::layout_platform()).name
                == "PlayStation Controller"
        })
    })
}

/// The end of the translation keys that explain the Guide button: its name on
/// the connected controller, or Linux, where Hydra can't tell what is in front
/// and the button only works with Hydra there.
pub fn guide_hint() -> &'static str {
    if cfg!(target_os = "linux") {
        "linux"
    } else if is_playstation() {
        "ps"
    } else {
        "xbox"
    }
}
