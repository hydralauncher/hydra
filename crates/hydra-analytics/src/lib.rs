//! Hydra's usage and error events.
//!
//! The app calls [`init`] once, then [`screen`], [`click`] and [`track`]. They
//! only touch memory: one short-lived background thread reads the remote
//! settings, writes the files and sends. There are no timers and nothing is
//! sent at quit ([`on_quit`] writes what is left to disk).
//!
//! Privacy guard: names are `&'static str` and event values are closed types,
//! so a game name, a path or typed text can't be passed by accident. Names
//! that don't look like `snake_case` identifiers count as `other`. The PC's
//! specs (`specs.rs`) are the one exception.
//!
//! The Decky plugin's backend runs once per request, so it can't count in
//! memory: [`once`] is its side of this crate.
//!
//! The local files, in `<userData>/analytics/`:
//!
//! - `state.json`: the bucket, the anonymous id, today's counts;
//! - `queue.jsonl`: events waiting to be sent, one per line;
//! - `counters.json`: this session's counts as a ready `ui_summary`;
//! - `kept.json`: what [`once`] holds between two runs;
//! - `crash.jsonl`: panics and crashes, sent at the next start.

mod clock;
mod code;
mod counters;
mod crash;
mod disk;
mod engine;
mod event;
pub mod once;
mod place;
mod settings;
mod specs;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

pub use code::{ErrorCode, set_known_codes};
pub use event::{
    CloudSaveAction, CloudSaveTrigger, DownloadStage, Event, Input, LaunchResult, Outcome,
    Protocol, RuntimeInstallFailure, RuntimeInstallTrigger, SaveLocationChange, Shop,
    SourceAddResult, Version, one_of,
};
pub use specs::{PcSpecs, WindowSpecs};

/// Hydra's self-hosted PostHog.
pub const HOST: &str = "https://posthog.hydralauncher.gg";

/// Whose events these are: their `app`, and their share in the remote settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    /// The desktop app.
    Neo,
    /// The plugin for Decky Loader.
    Decky,
}

impl App {
    pub(crate) fn name(self) -> &'static str {
        match self {
            App::Neo => "neo",
            App::Decky => "decky",
        }
    }
}

pub struct Options {
    pub app: App,
    /// `<userData>/analytics` (the plugin's is in its own state folder).
    pub dir: PathBuf,
    /// The user's switch (`usageAnalytics`, missing means on).
    pub enabled: bool,
    /// `HYDRA_ANALYTICS_DEBUG=1`: print every event, send and store nothing.
    pub debug: bool,
    /// [`HOST`] (the probe points it at a local server).
    pub host: String,
    pub token: String,
    pub settings_url: String,
    pub app_version: &'static str,
    /// The UI language (`pt-BR` counts as `pt`).
    pub locale: String,
    /// Whether the main window draws on the CPU, asked for each event.
    pub software_rendering: fn() -> bool,
    /// Asked for once, on the background thread, when there is something to send.
    pub pc: fn() -> PcSpecs,
    /// Asked for each event: the main window may not exist at first.
    pub window: fn() -> Option<WindowSpecs>,
    /// The app's shared HTTP client, asked for on the background thread.
    pub http_client: fn() -> reqwest::blocking::Client,
    /// [`sends_usage`] changed. Called on any thread, with this crate's lock
    /// held: hand the work to another thread and call nothing here.
    pub usage_changed: fn(),
}

impl Options {
    /// The build has a token and a settings URL, or only prints (debug mode).
    pub(crate) fn can_send(&self) -> bool {
        self.debug || !self.token.is_empty() && !self.settings_url.is_empty()
    }
}

// What a call needs to know before it takes any lock.
/// Screens, clicks and usage events are wanted.
pub(crate) const USAGE: u8 = 1;
/// Error events are wanted.
pub(crate) const ERRORS: u8 = 2;
/// Each screen and click is also its own event.
pub(crate) const DETAIL: u8 = 4;
/// Panics and crashes are written to disk.
pub(crate) const CRASHES: u8 = 8;
/// The remote settings are due again at [`NEXT_READ`].
pub(crate) const WATCH: u8 = 16;
/// Events are printed, and nothing is stored or sent.
pub(crate) const DEBUG: u8 = 32;

static FLAGS: AtomicU8 = AtomicU8::new(0);
/// When the remote settings are read again (`clock::up_ms`).
static NEXT_READ: AtomicU64 = AtomicU64::new(u64::MAX);

pub(crate) fn flags() -> u8 {
    FLAGS.load(Ordering::Relaxed)
}

pub(crate) fn set_flags(flags: u8) {
    FLAGS.store(flags, Ordering::Relaxed);
}

pub(crate) fn set_next_read(up_ms: u64) {
    NEXT_READ.store(up_ms, Ordering::Relaxed);
}

/// What `flags` say about [`sends_usage`].
pub(crate) fn usage_is_on(flags: u8) -> bool {
    flags & USAGE != 0 && flags & (WATCH | DEBUG) != 0
}

/// Screens, clicks and events are sent by this install: it is sampled (or in
/// debug mode) and switched on. False while the settings are being read.
pub fn sends_usage() -> bool {
    usage_is_on(flags())
}

/// Switched on, sampled or not (or not known yet).
pub fn is_enabled() -> bool {
    flags() != 0
}

/// The daily look at the remote settings, on the event that comes after it
/// is due.
fn refresh_settings(flags: u8) {
    if flags & WATCH != 0 && clock::up_ms() >= NEXT_READ.load(Ordering::Relaxed) {
        engine::read_settings_again();
    }
}

/// Once, early. Reads nothing and starts no thread: the first [`track`] does.
/// Does nothing in a build without a token or a settings URL (except in
/// debug mode).
pub fn init(options: Options) {
    clock::start();
    engine::init(options);
}

/// The switch in Settings. Off stops sending, drops everything queued and
/// deletes the local files.
pub fn set_enabled(enabled: bool) {
    engine::set_enabled(enabled);
}

/// The signed-in user's public id, or `None` when signed out. Call it again
/// whenever the session is read: only a change does anything. An id that
/// isn't a plain id (an email, say) counts as signed out.
pub fn set_user(id: Option<&str>) {
    engine::set_user(id.filter(|id| event::is_public_id(id)));
}

/// The UI language changed.
pub fn set_locale(code: &str) {
    engine::set_locale(code);
}

/// A screen is shown. Each call is one view, so call it on navigation, not
/// on every render.
pub fn screen(name: &'static str) {
    let flags = flags();
    if flags & USAGE != 0 {
        engine::screen(event::name(name));
    }
    refresh_settings(flags);
}

/// The screen on show changed without a view of its own: another of the app's
/// windows is in front again.
pub fn screen_again(name: &'static str) {
    if flags() & USAGE != 0 {
        engine::screen_again(event::name(name));
    }
}

/// None of the app's windows is on show: no time counts until the next
/// [`screen`] or [`screen_again`].
pub fn no_screen() {
    if flags() & USAGE != 0 {
        engine::no_screen();
    }
}

/// A button was used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    pub(crate) button: &'static str,
    pub(crate) input: Input,
    /// Which of the elements that share the button's name: a tab, a category,
    /// a place in a list.
    pub(crate) detail: Option<&'static str>,
    /// Where on a large button the pointer was.
    pub(crate) area: Option<&'static str>,
}

impl Click {
    pub fn new(button: &'static str, input: Input) -> Self {
        Click {
            button: event::name(button),
            input,
            detail: None,
            area: None,
        }
    }

    pub fn detail(mut self, detail: Option<&'static str>) -> Self {
        self.detail = detail.map(event::name);
        self
    }

    pub fn area(mut self, area: Option<&'static str>) -> Self {
        self.area = area.map(event::name);
        self
    }
}

/// Counts a click, on the screen last passed to [`screen`].
pub fn click(click: Click) {
    let flags = flags();
    if flags & USAGE == 0 {
        return;
    }
    engine::click(click);
    refresh_settings(flags);
}

/// [`click`], before the click's listeners run: until [`end_click`], one of
/// them can still say which element it was ([`detail`]).
pub fn begin_click(click: Click) {
    let flags = flags();
    if flags & USAGE == 0 {
        return;
    }
    engine::begin_click(click);
    refresh_settings(flags);
}

/// The listeners of the click passed to [`begin_click`] have run.
pub fn end_click() {
    // whatever the flags say now: a listener may have changed them
    engine::end_click();
}

/// [`Click::detail`] for the click under way ([`begin_click`]), when only its
/// listener knows it.
pub fn detail(button: &'static str, detail: &'static str) {
    if flags() & USAGE != 0 {
        engine::detail(event::name(button), event::name(detail));
    }
}

/// A search field was typed in. Only that: the text can't be passed.
pub fn typed(field: &'static str) {
    let flags = flags();
    if flags & USAGE == 0 {
        return;
    }
    engine::typed(event::name(field));
    refresh_settings(flags);
}

pub fn track(event: Event) {
    let flags = flags();
    if flags & USAGE != 0 {
        engine::track(event);
    }
    refresh_settings(flags);
}

/// An error was logged at `file:line` of Hydra's own code. Its text is only
/// read for a code ([`ErrorCode::of_text`]): it is neither kept nor sent.
/// Safe on any thread, the logger's included.
pub fn error_at(file: &str, line: u32, text: &str) {
    if flags() & ERRORS != 0 {
        engine::error_at(file, line, ErrorCode::of_text(text));
    }
}

/// The panic hook: where it happened and the captured backtrace's text. Adds
/// a line to the crash file. Takes none of this crate's locks.
pub fn panic_at(file: &str, line: u32, backtrace: &str) {
    if flags() & DEBUG != 0 {
        engine::debug_panic(file, line, backtrace);
    } else {
        crash::panic_at(file, line, backtrace);
    }
}

/// Windows' unhandled-exception filter. Allocates nothing.
pub fn crashed_with_exception(code: u32) {
    crash::exception(code);
}

/// The Unix signal handler (`"SIGSEGV"`). Allocates nothing.
pub fn crashed_with_signal(name: &'static str) {
    crash::signal(name);
}

/// The app is quitting: writes the counts and the queue to disk. Events
/// after this are dropped (a crash while quitting is still written).
pub fn on_quit() {
    engine::on_quit();
}
