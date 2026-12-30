//! Usage and error events: this side decides whether the
//! build sends any, and hands hydra-analytics what it asks for. Counting,
//! sampling, storing and sending are that crate's.
//!
//! Clicks come from gpui's click observer, which is only there while this
//! install sends usage; the names are `analytics_names.rs`'s. Screens come
//! from the places that navigate ([`show`]) and from the windows coming and
//! going ([`watch`]).

use std::cell::{Cell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{
    App, AppContext, BorrowAppContext, ClickEvent, ClickObservation, ClickObserver, ElementId,
    Global, Window, WindowId,
};
use hydra_analytics::{Event, Input, PcSpecs, Version, WindowSpecs};
pub use hydra_core::usage_switch::{PREF, enabled, starts_on};
use hydra_core::{config, logger};

use crate::analytics_names::{self as names, Found};

/// `HYDRA_ANALYTICS_DEBUG=1`: events are printed instead of sent.
fn debug() -> bool {
    std::env::var("HYDRA_ANALYTICS_DEBUG").is_ok_and(|v| v == "1")
}

/// PostHog's project token (public: it can only add events). Empty: no analytics.
fn posthog_token() -> String {
    config::runtime_or(
        "HYDRA_POSTHOG_TOKEN",
        env!("HYDRA_BUILD_HYDRA_POSTHOG_TOKEN"),
    )
}

/// The analytics' remote settings file. Empty: no analytics.
fn analytics_config_url() -> String {
    config::runtime_or(
        "HYDRA_ANALYTICS_CONFIG_URL",
        env!("HYDRA_BUILD_HYDRA_ANALYTICS_CONFIG_URL"),
    )
}

/// The switch shows: this build can send (or debug mode is on).
pub fn available() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        debug() || !posthog_token().is_empty() && !analytics_config_url().is_empty()
    })
}

/// [`init`] ran: nothing is watched in a build (or a run) that sends nothing.
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Once the database is open. Nothing starts here: [`started`] does that, after
/// the first frame.
pub fn init(user_data: &Path, enabled: bool, language: &str) {
    let debug = debug();
    let off = hydra_core::test_mode::account_writes_blocked()
        || cfg!(debug_assertions)
        || config::is_staging();
    if off && !debug {
        return;
    }
    ACTIVE.store(true, Ordering::Relaxed);
    hydra_analytics::init(hydra_analytics::Options {
        app: hydra_analytics::App::Neo,
        dir: user_data.join("analytics"),
        enabled,
        debug,
        host: hydra_analytics::HOST.into(),
        token: posthog_token(),
        settings_url: analytics_config_url(),
        app_version: config::app_version(),
        locale: hydra_i18n::I18n::new(language)
            .resolved_language()
            .to_string(),
        software_rendering: crate::theme::software_rendering,
        pc: pc_specs,
        window: || WINDOW_SPECS.lock().ok().and_then(|specs| specs.clone()),
        http_client: hydra_store::http_client,
        usage_changed: || crate::ui_thread::invoke(follow_usage),
    });
    hydra_analytics::set_known_codes(
        hydra_cloud_save::ERROR_CODES
            .iter()
            .chain(hydra_emulators::ERROR_CODES)
            .copied(),
    );
    logger::set_hooks(logger::Hooks {
        error: hydra_analytics::error_at,
        panic: hydra_analytics::panic_at,
        exception: hydra_analytics::crashed_with_exception,
        signal: hydra_analytics::crashed_with_signal,
    });
}

// ---- the PC ---------------------------------------------------------------

static WINDOW_SPECS: std::sync::Mutex<Option<WindowSpecs>> = std::sync::Mutex::new(None);
/// RandR found the main window's monitor (X11). From then on gpui's size
/// (every monitor together) doesn't replace RandR's. Read and written only
/// while `WINDOW_SPECS` is locked, so the two sizes can't overwrite each
/// other out of order.
static MONITOR_FOUND: AtomicBool = AtomicBool::new(false);

/// The main window's GPU and screen, once it exists.
pub fn note_window(gpu: &gpui::GpuSpecs, window: &Window, cx: &App) {
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(mut specs) = WINDOW_SPECS.lock() {
        *specs = Some(WindowSpecs {
            gpu: gpu.device_name.clone(),
            gpu_driver: format!("{} {}", gpu.driver_name, gpu.driver_info),
            screen: None,
        });
    }
    refresh_screen(window, cx);
}

/// The screen the window is on, in its own pixels, as gpui knows it. None
/// before Wayland names the window's output, which it does once the window
/// shows. On X11 every monitor together.
fn screen_of(window: &Window, cx: &App) -> Option<(u32, u32)> {
    let scale = window.scale_factor();
    let pixels = |length: gpui::Pixels| (f32::from(length) * scale).round() as u32;
    let size = window.display(cx)?.bounds().size;
    Some((pixels(size.width), pixels(size.height)))
}

/// `from_randr`: the size of the window's own monitor, from RandR (X11).
/// Otherwise gpui's size, which RandR's wins over once it exists.
fn set_screen(screen: Option<(u32, u32)>, from_randr: bool) {
    let (Some(screen), Ok(mut specs)) = (screen, WINDOW_SPECS.lock()) else {
        return;
    };
    if from_randr {
        MONITOR_FOUND.store(true, Ordering::Relaxed);
    } else if MONITOR_FOUND.load(Ordering::Relaxed) {
        return;
    }
    if let Some(specs) = specs.as_mut() {
        specs.screen = Some(screen);
    }
}

/// The user came to the main window: its screen again. The window may have
/// moved to another monitor, and at its start Wayland doesn't know it yet.
fn refresh_screen(window: &Window, cx: &App) {
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    #[cfg(target_os = "linux")]
    x11_screen::ask(window);
    set_screen(screen_of(window, cx), false);
}

/// On X11 gpui's display is the X screen: every monitor together, 4480x1440
/// for a 2560x1440 and a 1920x1080 side by side. RandR knows the monitor under
/// the window. Asked on a thread of its own, since it waits on the X server.
#[cfg(target_os = "linux")]
mod x11_screen {
    use std::sync::atomic::{AtomicBool, Ordering};

    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::xproto::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;

    /// A lookup is running.
    static ASKING: AtomicBool = AtomicBool::new(false);

    /// For an X11 window, asks RandR for its monitor, unless a lookup is
    /// running already. Until RandR answers, and if it never does, gpui's
    /// size stays: better than none.
    pub(super) fn ask(window: &Window) {
        let xid = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Xcb(handle)) => handle.window.get(),
            Ok(RawWindowHandle::Xlib(handle)) => handle.window as u32,
            _ => return,
        };
        if !ASKING.swap(true, Ordering::Relaxed) {
            let spawned = std::thread::Builder::new()
                .name("analytics-screen".into())
                .spawn(move || {
                    super::set_screen(monitor_under(xid), true);
                    ASKING.store(false, Ordering::Relaxed);
                });
            if spawned.is_err() {
                ASKING.store(false, Ordering::Relaxed);
            }
        }
    }

    /// The size of the monitor under the window's center, in pixels.
    fn monitor_under(xid: u32) -> Option<(u32, u32)> {
        let (connection, screen) = RustConnection::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        let geometry = connection.get_geometry(xid).ok()?.reply().ok()?;
        let origin = connection
            .translate_coordinates(xid, root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let x = i32::from(origin.dst_x) + i32::from(geometry.width) / 2;
        let y = i32::from(origin.dst_y) + i32::from(geometry.height) / 2;
        let monitors = connection
            .randr_get_monitors(root, true)
            .ok()?
            .reply()
            .ok()?
            .monitors;
        let contains = |m: &&x11rb::protocol::randr::MonitorInfo| {
            let (left, top) = (i32::from(m.x), i32::from(m.y));
            (left..left + i32::from(m.width)).contains(&x)
                && (top..top + i32::from(m.height)).contains(&y)
        };
        // a window off every monitor: the primary one, or the first
        let monitor = monitors
            .iter()
            .find(contains)
            .or_else(|| monitors.iter().find(|m| m.primary))
            .or_else(|| monitors.first())?;
        Some((u32::from(monitor.width), u32::from(monitor.height)))
    }
}

fn pc_specs() -> PcSpecs {
    let (cpu, memory_bytes) = match sysinfo::System::new() {
        Ok(mut system) => {
            system.refresh_memory();
            system.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
            (
                system.cpus().first().map(|cpu| cpu.brand().to_string()),
                system.total_memory(),
            )
        }
        Err(_) => (None, 0),
    };
    let version = sysinfo::System::os_version().ok();
    PcSpecs {
        os_version: if cfg!(target_os = "linux") {
            let name = sysinfo::System::name().unwrap_or_default();
            Some(format!("{name} {}", version.unwrap_or_default()))
        } else {
            version
        },
        cpu,
        device: None,
        memory_bytes,
    }
}

/// Once, when the UI thread takes jobs and before the first window.
pub fn install(cx: &mut App) {
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let windows = cx.new(|_| Watcher);
    cx.set_global(WatcherGlobal(windows));
    cx.on_window_closed(|_, id| {
        screens(|s| {
            s.windows.retain(|w| w.id != id);
            s.report();
        });
    })
    .detach();
    // on since init (debug mode): the callback came before this thread did
    if hydra_analytics::sends_usage() {
        follow_usage(cx);
    }
}

/// `app_start`, once the first frame is on screen (or, hidden, once the tray
/// is up).
pub fn started(process_start: Instant, hidden: bool) {
    static SENT: AtomicBool = AtomicBool::new(false);
    if SENT.swap(true, Ordering::Relaxed) {
        return;
    }
    hydra_analytics::track(Event::AppStart {
        start_ms: u32::try_from(process_start.elapsed().as_millis()).unwrap_or(u32::MAX),
        hidden,
    });
    updated();
}

const LAST_VERSION: &str = "lastStartedVersion";

/// The switch in Settings > General. Off forgets.
pub fn set_enabled(enabled: bool) {
    hydra_analytics::set_enabled(enabled);
    if !enabled {
        crate::app::storage_remove(LAST_VERSION);
    }
}

/// `update_installed`, on the first start of another version.
fn updated() {
    if !ACTIVE.load(Ordering::Relaxed) || !hydra_analytics::is_enabled() {
        return;
    }
    let version = config::app_version();
    let last = crate::app::storage_get(LAST_VERSION);
    if last.as_deref() == Some(version) {
        return;
    }
    crate::app::storage_set(LAST_VERSION, version);
    if let Some(last) = last {
        hydra_analytics::track(Event::UpdateInstalled {
            from: Version::from(last.as_str()),
            to: Version::from(version),
        });
    }
}

// ---- clicks ---------------------------------------------------------------

/// This install started or stopped sending usage. Installing the observer
/// redraws every window once.
fn follow_usage(cx: &mut App) {
    let on = hydra_analytics::sends_usage();
    cx.set_click_observer(on.then_some(on_click as ClickObserver));
    if on {
        screens(Screens::report_again);
    }
}

#[derive(Clone, Copy)]
enum Click {
    None,
    /// No element of it has a name so far.
    Unknown(Input),
    /// By this name.
    Counted(&'static str),
}

thread_local! {
    /// The click being dispatched.
    static CLICK: Cell<Click> = const { Cell::new(Click::None) };
}

/// A click is reported for the element under the pointer and then for each
/// clickable one around it: the first with a name counts, else one `other`.
fn on_click(click: &ClickObservation<'_>, window: &Window, cx: &mut App) {
    let before = CLICK.get();
    if matches!(before, Click::Counted(_)) {
        return;
    }
    if matches!(before, Click::None) {
        TYPING.set(None);
        // the user is in this window, whatever gpui said last
        let id = window.window_handle().window_id();
        screens(|s| s.set_front(id));
    }
    let input = if click.event.is_keyboard() {
        Input::Keyboard
    } else {
        Input::Mouse
    };
    let now = match names::element(click.id) {
        // at once: the listener may leave the screen
        Found::Button(name, detail) => {
            hydra_analytics::begin_click(
                hydra_analytics::Click::new(name, input)
                    .detail(detail)
                    .area(area(click)),
            );
            Click::Counted(name)
        }
        Found::Unknown => Click::Unknown(input),
        Found::Skip => return,
    };
    CLICK.set(now);
    if matches!(before, Click::None) {
        // after the click's whole dispatch
        cx.defer(|_| end_click());
    }
}

/// The click under way has no named element: count it, on the screen it was on.
fn count_unknown() {
    if let Click::Unknown(input) = CLICK.get() {
        CLICK.set(Click::Counted(names::OTHER));
        hydra_analytics::click(hydra_analytics::Click::new(names::OTHER, input));
    }
}

fn end_click() {
    count_unknown();
    CLICK.set(Click::None);
    hydra_analytics::end_click();
}

/// A press that no click listener hears (a menu that opens on the press, a
/// caption button): counted by hand.
pub fn pressed(button: &'static str) {
    used(button, Input::Mouse);
}

/// The same, named by the element's id (a slider).
pub fn pressed_on(id: &'static str) {
    if let Found::Button(button, detail) = names::element(&ElementId::Name(id.into())) {
        used_one(button, detail, Input::Mouse);
    }
}

/// The same, for a key.
pub fn typed(button: &'static str) {
    used(button, Input::Keyboard);
}

pub fn used(button: &'static str, input: Input) {
    used_one(button, None, input);
}

/// The same, with which of the elements that share the name.
pub fn used_one(button: &'static str, detail: Option<&'static str>, input: Input) {
    if hydra_analytics::sends_usage() {
        TYPING.set(None);
        hydra_analytics::click(hydra_analytics::Click::new(button, input).detail(detail));
    }
}

/// Which of the elements that share a name was clicked, from the click's own
/// listener: for what the element's id can't say. Dropped when the click under
/// way counted as another button (one inside this one).
pub fn detail(button: &'static str, detail: &'static str) {
    if matches!(CLICK.get(), Click::Counted(name) if name == button) {
        hydra_analytics::detail(button, detail);
    }
}

/// From this size on, where the pointer was on a button says something: a
/// card's cover or its title, a banner's side.
const WIDE: f32 = 240.0;
const TALL: f32 = 120.0;
/// Where a side's middle part starts and ends.
const ONE_THIRD: f32 = 1.0 / 3.0;
const TWO_THIRDS: f32 = 2.0 / 3.0;

fn area(click: &ClickObservation<'_>) -> Option<&'static str> {
    let ClickEvent::Mouse(mouse) = click.event else {
        return None;
    };
    let (at, bounds) = (mouse.up.position, click.bounds);
    area_at(
        f32::from(at.x - bounds.origin.x),
        f32::from(at.y - bounds.origin.y),
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
    )
}

/// The third of the width and of the height a point is in; a side that is too
/// short to tell counts as its middle.
fn area_at(x: f32, y: f32, width: f32, height: f32) -> Option<&'static str> {
    const AREAS: [[&str; 3]; 3] = [
        ["top_left", "top", "top_right"],
        ["left", "center", "right"],
        ["bottom_left", "bottom", "bottom_right"],
    ];
    let third = |at: f32, length: f32| match at / length {
        ..ONE_THIRD => 0,
        ONE_THIRD..TWO_THIRDS => 1,
        _ => 2,
    };
    let (is_wide, is_tall) = (width >= WIDE, height >= TALL);
    if !is_wide && !is_tall {
        return None;
    }
    let column = if is_wide { third(x, width) } else { 1 };
    let row = if is_tall { third(y, height) } else { 1 };
    Some(AREAS[row][column])
}

// ---- searches -------------------------------------------------------------

thread_local! {
    /// The search field that was typed in last, until something else is used.
    static TYPING: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// A hash of the text the app itself is putting in a field.
    static FILLED: Cell<Option<u64>> = const { Cell::new(None) };
}

fn hash_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// The text of a search or filter field changed. Counted once, until the user
/// does something else. `text` is only looked at to leave out a field that was
/// cleared or that the app filled in ([`filled`]): it goes nowhere.
pub fn searched(field: &'static str, text: &str) {
    let filled = FILLED.take();
    if text.is_empty() || !hydra_analytics::sends_usage() || filled == Some(hash_of(text)) {
        return;
    }
    if TYPING.replace(Some(field)) != Some(field) {
        hydra_analytics::typed(field);
    }
}

/// The app puts `text` in a search field (a recent search, the page's own
/// query): its change is no typing.
pub fn filled(text: &str) {
    FILLED.set(Some(hash_of(text)));
}

// ---- screens --------------------------------------------------------------

/// Observes the windows' activation (gpui needs an entity for it).
struct Watcher;

struct WatcherGlobal(gpui::Entity<Watcher>);

impl Global for WatcherGlobal {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Main,
    BigPicture,
    /// One screen of its own, seen again each time the user comes to it.
    Other,
}

struct Shown {
    id: WindowId,
    kind: Kind,
    /// Empty until the window has one.
    screen: &'static str,
    /// A hash of what the screen shows, to tell two games apart.
    view: u64,
    visible: bool,
    /// This view was counted.
    counted: bool,
}

struct Screens {
    /// The app's windows, the one in front last.
    windows: Vec<Shown>,
    /// What hydra-analytics was told last.
    told: Option<&'static str>,
}

thread_local! {
    static SCREENS: RefCell<Screens> = const {
        RefCell::new(Screens { windows: Vec::new(), told: None })
    };
}

fn screens<R>(f: impl FnOnce(&mut Screens) -> R) -> R {
    SCREENS.with(|s| f(&mut s.borrow_mut()))
}

impl Screens {
    /// The front window's screen, counted once per view. Without any window on
    /// show, no time counts.
    fn report(&mut self) {
        let front = self
            .windows
            .iter_mut()
            .rev()
            .find(|w| w.visible && !w.screen.is_empty());
        let Some(window) = front else {
            if self.told.take().is_some() {
                count_unknown();
                hydra_analytics::no_screen();
            }
            return;
        };
        let screen = window.screen;
        if !std::mem::replace(&mut window.counted, true) {
            count_unknown();
            hydra_analytics::screen(screen);
        } else if self.told != Some(screen) {
            count_unknown();
            hydra_analytics::screen_again(screen);
        }
        self.told = Some(screen);
    }

    /// Usage is sent from now on: what is on show counts from here.
    fn report_again(&mut self) {
        self.told = None;
        self.report();
    }

    fn window(&mut self, id: WindowId) -> Option<&mut Shown> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    fn set_visible(&mut self, id: WindowId, visible: bool) {
        if let Some(window) = self.window(id)
            && window.visible != visible
        {
            window.visible = visible;
            self.report();
        }
    }

    /// The user is in this window now.
    fn set_front(&mut self, id: WindowId) {
        let Some(index) = self.windows.iter().position(|w| w.id == id) else {
            return;
        };
        if index + 1 == self.windows.len() && self.windows[index].visible {
            return;
        }
        let mut window = self.windows.remove(index);
        // a hide and a show close together report nothing
        window.visible = true;
        if window.kind == Kind::Other {
            window.counted = false;
        }
        self.windows.push(window);
        self.report();
    }
}

fn watch_window(window: &mut Window, kind: Kind, screen: &'static str, cx: &mut App) {
    if !cx.has_global::<WatcherGlobal>() {
        return;
    }
    let id = window.window_handle().window_id();
    window
        .observe_window_visibility(move |visibility, _, _| {
            screens(|s| s.set_visible(id, visibility.is_visible()));
        })
        .detach();
    cx.update_global(|watcher: &mut WatcherGlobal, cx| {
        watcher.0.update(cx, |_, cx| {
            cx.observe_window_activation(window, move |_, window, cx| {
                if window.is_window_active() {
                    screens(|s| s.set_front(id));
                    if kind == Kind::Main {
                        refresh_screen(window, cx);
                    }
                }
            })
            .detach();
        })
    });
    let shown = Shown {
        id,
        kind,
        screen,
        view: 0,
        visible: window.is_visible(),
        counted: false,
    };
    let active = window.is_window_active();
    screens(|s| {
        // a window that opens without the focus stays behind (the friends
        // list at the app's start)
        let index = if active || kind != Kind::Other {
            s.windows.len()
        } else {
            0
        };
        s.windows.insert(index, shown);
        s.report();
    });
}

/// The main window, before it shows its first page ([`show`]).
pub fn watch_main(window: &mut Window, cx: &mut App) {
    watch_window(window, Kind::Main, "", cx);
}

/// Big Picture's window, before it shows its first page ([`show`]).
pub fn watch_big_picture(window: &mut Window, cx: &mut App) {
    watch_window(window, Kind::BigPicture, "", cx);
}

/// A window with one screen (`window.chat`): counted each time the user comes
/// to it.
pub fn watch(window: &mut Window, screen: &'static str, cx: &mut App) {
    watch_window(window, Kind::Other, screen, cx);
}

/// `window` navigated. `view` tells two pages of the same screen apart (a
/// game's path); it is hashed here and goes nowhere.
pub fn show(window: WindowId, screen: &'static str, view: &str) {
    show_view(|w| w.id == window, screen, hash_of(view));
}

/// The main window shows another part of its page (a Settings category).
pub fn show_in_main(screen: &'static str) {
    show_view(|w| w.kind == Kind::Main, screen, hash_of(""));
}

fn show_view(is: impl Fn(&Shown) -> bool, screen: &'static str, view: u64) {
    screens(|s| {
        let Some(index) = s.windows.iter().position(is) else {
            return;
        };
        // who navigates is in that window
        let window = if s.windows[index].visible {
            let window = s.windows.remove(index);
            s.windows.push(window);
            s.windows.last_mut()
        } else {
            s.windows.get_mut(index)
        };
        let Some(window) = window else {
            return;
        };
        let changed = window.screen != screen || window.view != view;
        window.screen = screen;
        window.view = view;
        if changed {
            window.counted = false;
        }
        s.report();
    });
}

/// The window was just hidden (to the tray, or by Big Picture): gpui reports
/// that later.
pub fn hidden(window: &Window) {
    let id = window.window_handle().window_id();
    screens(|s| s.set_visible(id, false));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_button_is_split_where_it_is_large() {
        // a banner
        assert_eq!(area_at(10.0, 10.0, 900.0, 300.0), Some("top_left"));
        assert_eq!(area_at(450.0, 150.0, 900.0, 300.0), Some("center"));
        assert_eq!(area_at(899.0, 299.0, 900.0, 300.0), Some("bottom_right"));
        // a row and a cover
        assert_eq!(area_at(899.0, 1.0, 900.0, 40.0), Some("right"));
        assert_eq!(area_at(1.0, 299.0, 180.0, 300.0), Some("bottom"));
        // a button
        assert_eq!(area_at(10.0, 10.0, 120.0, 40.0), None);
    }

    #[test]
    fn a_point_off_the_button_stays_on_its_edge() {
        assert_eq!(area_at(-5.0, 400.0, 900.0, 300.0), Some("bottom_left"));
    }
}
