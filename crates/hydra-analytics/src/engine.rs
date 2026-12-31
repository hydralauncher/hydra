//! The one place with state: what is counted, what is queued, and the
//! background thread's work. Callers hold the lock for memory only; the
//! thread does every read, write and request without it.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::clock::{self, DAY, MINUTE};
use crate::code::ErrorCode;
use crate::counters::Counters;
use crate::crash::{self, Record};
use crate::disk::{Files, Snapshot, State};
use crate::event::{self, Event};
use crate::place::{self, Frame};
use crate::settings::{self, Gates, Settings};
use crate::{App, CRASHES, Click, DEBUG, DETAIL, ERRORS, Options, USAGE, WATCH};

/// The contract's caps, a day.
struct Caps {
    events: u32,
    /// Single screens and clicks stop here, so that they never take the room
    /// of the summaries and the other events.
    detail: u32,
    errors: u32,
    /// Logged errors stop here: a start without a connection logs several, and
    /// the panics and crashes keep the rest of the day's room.
    logged: u32,
}

const CAPS: Caps = Caps {
    events: 60,
    detail: 40,
    errors: 10,
    logged: 5,
};
/// For the accounts on the remote list.
const LISTED_CAPS: Caps = Caps {
    events: 500,
    detail: 400,
    errors: 50,
    logged: 25,
};

const MAX_QUEUE: usize = 100;
const MAX_QUEUE_BYTES: usize = 256 * 1024;
/// Events kept while the settings are being read.
const MAX_DRAFTS: usize = 60;
const MAX_PLACES: usize = 200;

/// Events this close together go in one request.
const SEND_EVERY: u64 = 5 * MINUTE;
/// This many go without waiting.
const SEND_AT: usize = 20;
/// A crash loses at most this much counting.
const SAVE_EVERY: u64 = 5 * MINUTE;
const SEND_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Never set up, switched off, or quitting.
    Idle,
    /// The settings aren't read yet: everything is kept in memory.
    Pending,
    /// This install sends something.
    On,
    /// Not sampled, or the settings can't be read.
    Off,
}

/// An event before its identity is known.
pub(crate) struct Draft {
    pub name: &'static str,
    pub properties: Map<String, Value>,
    pub up: u64,
    /// A single screen or click, or a logged error: it stops below the cap.
    pub minor: bool,
}

impl Draft {
    fn is_error(&self) -> bool {
        is_error(self.name)
    }
}

/// The events the error share is of, not the usage share.
fn is_error(name: &str) -> bool {
    matches!(name, EXCEPTION | COMMAND_FAILED)
}

pub(crate) const EXCEPTION: &str = "$exception";
pub(crate) const COMMAND_FAILED: &str = "command_failed";
pub(crate) const SUMMARY: &str = "ui_summary";

/// What a stored line says it is.
#[derive(Deserialize)]
struct Head<'a> {
    event: &'a str,
}

struct Line {
    sequence: u64,
    error: bool,
    text: Arc<str>,
}

struct Engine {
    options: Option<Arc<Options>>,
    phase: Phase,
    /// Grows when the switch moves: work started before it is dropped.
    generation: u64,
    /// The thread runs.
    working: bool,
    quitting: bool,
    /// This run only hands its events out ([`take`]): no thread starts.
    collecting: bool,
    // what the thread has to do
    wipe: bool,
    read_settings: bool,
    send: bool,
    save_queue: bool,
    save_state: bool,
    save_counters: bool,
    remove_crashes: bool,

    /// The settings were asked for.
    started: bool,
    gates: Gates,
    /// What was read last; never stored.
    settings: Option<Settings>,
    /// The PC, read before the first event is sent.
    pc: Option<Map<String, Value>>,
    state: Option<State>,
    /// The app's word on who is signed in, once it gave one.
    user: Option<Option<String>>,
    locale: String,
    drafts: Vec<Draft>,
    /// The `ui_click` of a click whose listeners still run ([`begin_click`]).
    held: Option<Draft>,
    /// Sent once a day ([`run`]).
    daily: Option<Draft>,
    counters: Counters,
    counters_saved: u64,
    queue: VecDeque<Line>,
    queue_bytes: usize,
    sequence: u64,
    last_send: Option<u64>,
    /// A request failed: nothing more is sent until the next start.
    send_failed: bool,
    /// Error places (file, line, code) sent this session.
    places: Option<HashSet<(String, u32, Option<String>)>>,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
/// Held around the files, taken before [`ENGINE`]'s lock.
static DISK: Mutex<()> = Mutex::new(());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn with<R>(f: impl FnOnce(&mut Engine) -> R) -> Option<R> {
    lock(&ENGINE).as_mut().map(f)
}

// ---- the app's side ------------------------------------------------------

pub fn init(options: Options) {
    if !options.can_send() {
        return;
    }
    let mut engine = lock(&ENGINE);
    if engine.is_some() {
        return;
    }
    let files = Files::new(options.dir.clone());
    if !options.debug {
        if options.enabled {
            // for a crash before the first event
            files.create();
        }
        crash::arm(
            &files.crashes(),
            options.app_version,
            options.software_rendering,
        );
    }
    let mut new = Engine::new(&options.locale);
    let enabled = options.enabled;
    new.options = Some(Arc::new(options));
    if enabled {
        new.enable();
    } else if files.exists() {
        // switched off just before the last run ended
        new.wipe = true;
        new.wake();
    }
    *engine = Some(new);
}

pub fn set_enabled(enabled: bool) {
    with(|engine| {
        if engine.quitting || enabled == (engine.phase != Phase::Idle) {
            return;
        }
        if enabled {
            engine.enable();
            // the app is up: no need to wait for its next event
            if engine.phase == Phase::Pending {
                engine.start();
            }
        } else {
            engine.disable();
            engine.wake();
        }
    });
}

pub fn set_user(id: Option<&str>) {
    with(|engine| {
        // the user before this one clicked
        engine.release_click();
        let user = Some(id.map(str::to_string));
        let left = matches!(&engine.user, Some(Some(_))) && engine.user != user;
        engine.user = user;
        if left && engine.phase == Phase::Pending {
            // what waits for the settings is the last user's
            engine.drafts.clear();
            engine.counters.reset();
        }
        if engine.phase == Phase::On || engine.phase == Phase::Off {
            engine.follow_user();
            engine.wake();
        }
    });
}

pub fn set_locale(code: &str) {
    with(|engine| {
        engine.release_click();
        engine.locale = event::language(code);
    });
}

pub fn screen(name: &'static str) {
    with(|engine| {
        let now = engine.count();
        engine.counters.screen(name, now);
        if crate::flags() & DETAIL != 0 {
            engine.emit(Draft {
                name: "$screen",
                properties: object(json!({ "$screen_name": name })),
                up: now,
                minor: true,
            });
        }
        engine.wake();
    });
}

pub fn screen_again(name: &'static str) {
    with(|engine| {
        let now = engine.count();
        engine.counters.screen_again(name, now);
        engine.wake();
    });
}

pub fn no_screen() {
    with(|engine| {
        engine.count();
        engine.counters.no_screen();
        engine.wake();
    });
}

pub fn click(click: Click) {
    with(|engine| {
        engine.hold_click(click, crate::flags() & DETAIL != 0);
        engine.release_click();
        engine.wake();
    });
}

/// [`click`], with its `ui_click` kept back until [`end_click`], or until
/// something else is sent: [`detail`] can still add to it.
pub fn begin_click(click: Click) {
    with(|engine| {
        engine.hold_click(click, crate::flags() & DETAIL != 0);
        engine.wake();
    });
}

pub fn end_click() {
    with(|engine| {
        if engine.release_click() {
            engine.wake();
        }
    });
}

pub fn detail(button: &'static str, detail: &'static str) {
    with(|engine| engine.add_detail(button, detail));
}

pub fn typed(field: &'static str) {
    with(|engine| {
        let now = engine.count();
        engine.counters.typed(field, now);
        engine.wake();
    });
}

pub fn track(event: Event) {
    let (name, properties) = event.into_parts();
    with(|engine| {
        engine.emit(Draft {
            name,
            properties,
            up: clock::up_ms(),
            minor: false,
        });
        // the first event after the start reads the settings
        if engine.phase == Phase::Pending && !engine.started {
            engine.start();
        } else {
            engine.wake();
        }
    });
}

pub fn error_at(file: &str, line: u32, code: Option<ErrorCode>) {
    let file = place::clean_file(file);
    if !place::is_public(&file) {
        return;
    }
    with(|engine| {
        // Once per session for each place and code. A lost connection fails
        // every request at once, each from its own place: those count once
        // per session for each code, wherever they happen.
        let places = engine.places.get_or_insert_default();
        let key = match &code {
            Some(code) if code.is_connectivity() => (String::new(), 0, Some(code.as_str().into())),
            _ => (
                file.clone(),
                line,
                code.as_ref().map(|c| c.as_str().to_string()),
            ),
        };
        if places.len() >= MAX_PLACES || !places.insert(key) {
            return;
        }
        let mut properties = json!({
            "$exception_list": place::exception(
                "Error",
                &format!("{file}:{line}"),
                true,
                true,
                &[Frame::at(&file, line)],
            ),
        });
        if let (Some(code), Some(object)) = (&code, properties.as_object_mut()) {
            object.insert("error_code".into(), json!(code.as_str()));
        }
        engine.emit(Draft {
            name: EXCEPTION,
            properties: object(properties),
            up: clock::up_ms(),
            minor: true,
        });
        if engine.phase == Phase::On {
            engine.wake();
        }
    });
}

/// Debug mode only.
pub fn debug_panic(file: &str, line: u32, backtrace: &str) {
    let properties = object(crash::debug_panic(file, line, backtrace));
    // the panicking thread may hold the lock
    if let Ok(mut engine) = ENGINE.try_lock()
        && let Some(engine) = engine.as_mut()
        && engine.is_debug()
        && engine.phase == Phase::On
    {
        engine.emit(Draft {
            name: EXCEPTION,
            properties,
            up: clock::up_ms(),
            minor: false,
        });
    }
}

pub fn read_settings_again() {
    with(|engine| {
        if matches!(engine.phase, Phase::On | Phase::Off) {
            engine.start();
        }
    });
}

pub fn on_quit() {
    let save = with(|engine| {
        if engine.quitting {
            return false;
        }
        engine.release_click();
        engine.quitting = true;
        crate::set_flags(crate::flags() & CRASHES);
        if engine.phase == Phase::On && engine.gates.usage {
            engine.counters.touch(clock::up_ms());
            if engine.is_debug() {
                engine.flush_counters();
            }
            engine.save_counters = true;
        }
        engine.wipe || engine.phase == Phase::On || engine.wants_save()
    });
    if save == Some(true) {
        save_files();
    }
}

// ---- a program that runs once per request (`once.rs`) ----------------------

/// From now on this run's events wait for [`take`].
pub fn collect(options: Options) {
    init(options);
    with(|engine| engine.collecting = true);
}

pub fn take() -> Vec<Draft> {
    with(|engine| std::mem::take(&mut engine.drafts)).unwrap_or_default()
}

/// What [`run`] came to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ran {
    /// The remote settings were read: the drafts are done with.
    pub known: bool,
    /// This install sends something.
    pub sends: bool,
    /// Something is still queued: the request failed.
    pub left: bool,
}

/// Everything at once, on this thread: reads the settings, queues `drafts`
/// (and `daily`, unless today's went) and sends the queue.
///
/// `forgotten` is asked once the settings are read, which can take long: true
/// deletes everything and sends nothing (`None`). From then on this run holds
/// the folder's lock, so no wipe comes before the send is over. `queued` is
/// called when the drafts need no other copy: they are in the queue's file,
/// before anything is sent, or that couldn't be written and they were sent.
pub fn run(
    options: Options,
    user: Option<&str>,
    drafts: Vec<Draft>,
    daily: Draft,
    forgotten: impl FnOnce() -> bool,
    queued: impl FnOnce(),
) -> Option<Ran> {
    let files = Files::new(options.dir.clone());
    init(options);
    let reads = with(|engine| {
        engine.user = Some(user.map(str::to_string));
        engine.daily = Some(daily);
        if engine.phase == Phase::On {
            // debug mode: only printed
            engine.follow_user();
            engine.emit_drafts(drafts);
            return false;
        }
        engine.drafts = drafts;
        engine.started = true;
        engine.working = true;
        true
    });
    // nothing is stored in debug mode
    let mut queued = (reads == Some(true)).then_some(queued);
    let mut held = None;
    if reads == Some(true) {
        read_settings();
        held = files.lock();
        if held.is_none() {
            return Some(Ran::default());
        }
        let ran = state_of_run();
        // an install that isn't sampled has deleted its events itself
        let unsampled = ran.known && !ran.sends;
        if !unsampled && forgotten() {
            files.wipe();
            return None;
        }
        if save_files()
            && ran.sends
            && let Some(queued) = queued.take()
        {
            queued();
        }
    }
    work();
    let ran = state_of_run();
    if ran.sends
        && !ran.left
        && let Some(queued) = queued
    {
        queued();
    }
    drop(held);
    Some(ran)
}

fn state_of_run() -> Ran {
    with(|engine| Ran {
        known: engine.is_debug() || engine.settings.is_some(),
        sends: engine.phase == Phase::On,
        left: !engine.queue.is_empty(),
    })
    .unwrap_or_default()
}

// ---- the state -----------------------------------------------------------

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

impl Engine {
    fn new(locale: &str) -> Self {
        Engine {
            locale: event::language(locale),
            options: None,
            phase: Phase::Idle,
            generation: 0,
            working: false,
            quitting: false,
            collecting: false,
            wipe: false,
            read_settings: false,
            send: false,
            save_queue: false,
            save_state: false,
            save_counters: false,
            remove_crashes: false,
            started: false,
            gates: Gates::default(),
            settings: None,
            pc: None,
            state: None,
            user: None,
            drafts: Vec::new(),
            held: None,
            daily: None,
            counters: Counters::default(),
            counters_saved: 0,
            queue: VecDeque::new(),
            queue_bytes: 0,
            sequence: 0,
            last_send: None,
            send_failed: false,
            places: None,
        }
    }

    fn is_debug(&self) -> bool {
        self.options.as_ref().is_some_and(|o| o.debug)
    }

    fn set_flags(&self, flags: u8) {
        let before = crate::flags();
        crate::set_flags(flags);
        if crate::usage_is_on(before) != crate::usage_is_on(flags)
            && let Some(options) = &self.options
        {
            (options.usage_changed)();
        }
    }

    fn enable(&mut self) {
        if self.is_debug() {
            // everything is on, and nothing is read or stored
            self.state = Some(State::draw());
            self.phase = Phase::On;
            self.gates = Gates {
                usage: true,
                errors: true,
                detail: true,
                listed: false,
            };
            self.pc = self.options.as_ref().map(|o| (o.pc)().properties());
            self.set_flags(USAGE | ERRORS | DETAIL | DEBUG);
            self.follow_user();
            return;
        }
        self.phase = Phase::Pending;
        self.set_flags(USAGE | ERRORS | CRASHES);
    }

    fn disable(&mut self) {
        self.set_flags(0);
        crate::set_next_read(u64::MAX);
        self.generation += 1;
        self.phase = Phase::Idle;
        self.gates = Gates::default();
        self.settings = None;
        self.state = None;
        self.drafts.clear();
        self.held = None;
        self.counters.reset();
        self.queue.clear();
        self.queue_bytes = 0;
        self.places = None;
        self.last_send = None;
        self.started = false;
        self.read_settings = false;
        self.send = false;
        self.save_queue = false;
        self.save_state = false;
        self.save_counters = false;
        self.remove_crashes = false;
        self.wipe = true;
    }

    /// Asks the thread to read the settings.
    fn start(&mut self) {
        self.started = true;
        self.read_settings = true;
        crate::set_next_read(clock::up_ms() + DAY);
        self.wake();
    }

    /// The thread isn't running, and there is something for it to do.
    fn wake(&mut self) {
        if self.working || self.quitting || self.collecting || !self.has_work() {
            return;
        }
        self.working = std::thread::Builder::new()
            .name("analytics".into())
            .spawn(work)
            .is_ok();
    }

    fn has_work(&self) -> bool {
        self.wipe || self.read_settings || self.wants_save() || self.wants_send()
    }

    fn wants_save(&self) -> bool {
        let on = self.phase == Phase::On;
        // who is signed in is kept while nothing is sent, too
        let state = self.save_state && (on || self.phase == Phase::Off);
        let events = self.save_queue || self.save_counters || self.remove_crashes;
        !self.is_debug() && (state || on && events)
    }

    fn wants_send(&self) -> bool {
        self.phase == Phase::On && self.send && !self.send_failed && !self.queue.is_empty()
    }

    /// Before each counted action: the time since the last one, and what is
    /// due by now. Returns the time.
    fn count(&mut self) -> u64 {
        let now = clock::up_ms();
        self.counters.touch(now);
        if self.phase != Phase::On {
            return now;
        }
        if self.counters.is_due(now) {
            self.flush_counters();
            self.counters.touch(now);
        } else if now.saturating_sub(self.counters_saved) >= SAVE_EVERY && !self.is_debug() {
            self.counters_saved = now;
            self.save_counters = true;
        }
        now
    }

    /// Counts a click and, when single events are wanted (`detailed`), keeps
    /// its `ui_click` until [`Self::release_click`].
    fn hold_click(&mut self, click: Click, detailed: bool) {
        self.release_click();
        let now = self.count();
        self.counters.click(click, now);
        if !detailed {
            return;
        }
        let mut properties = object(json!({
            "screen": self.counters.current(),
            "button": click.button,
            "input": click.input.name(),
        }));
        if let Some(detail) = click.detail {
            properties.insert("detail".into(), json!(detail));
        }
        if let Some(area) = click.area {
            properties.insert("area".into(), json!(area));
        }
        self.held = Some(Draft {
            name: "ui_click",
            properties,
            up: now,
            minor: true,
        });
    }

    fn add_detail(&mut self, button: &'static str, detail: &'static str) {
        self.counters.detail(button, detail);
        if let Some(held) = &mut self.held
            && held.properties.get("button").and_then(Value::as_str) == Some(button)
        {
            held.properties.insert("detail".into(), json!(detail));
        }
    }

    /// Emits the click kept back. True when there was one.
    fn release_click(&mut self) -> bool {
        let Some(held) = self.held.take() else {
            return false;
        };
        self.emit(held);
        true
    }

    /// The counts so far become a `ui_summary`.
    fn flush_counters(&mut self) {
        if !self.counters.is_empty() {
            let draft = self.summary();
            self.emit(draft);
        }
        self.counters.reset();
        self.save_counters = true;
    }

    fn summary(&self) -> Draft {
        Draft {
            name: SUMMARY,
            properties: self.counters.properties(),
            up: self.counters.last(),
            minor: false,
        }
    }

    /// Signing in sends `$identify` once; signing out draws a new anonymous
    /// id.
    fn follow_user(&mut self) {
        let Some(user) = self.user.clone() else {
            return;
        };
        let Some(state) = &self.state else {
            return;
        };
        let before = state.user.clone();
        if before != user {
            if before.is_some() {
                // what was counted is the old user's
                if self.phase == Phase::On && self.gates.usage {
                    self.flush_counters();
                }
                if let Some(state) = &mut self.state {
                    state.anonymous_id = uuid::Uuid::new_v4().to_string();
                }
            }
            if let Some(state) = &mut self.state {
                state.user = user;
                state.identified = false;
            }
            self.save_state = true;
        }
        self.follow_list();
        self.identify();
    }

    /// Another account signed in or out: it may be on the list, or the last
    /// one was. What is queued already still goes.
    fn follow_list(&mut self) {
        let (Some(settings), Some(state)) = (&self.settings, &self.state) else {
            return;
        };
        let gates = settings.gates(state.bucket, state.user.as_deref());
        if gates == self.gates {
            return;
        }
        match self.phase {
            Phase::On => {
                self.send = true;
                self.set_gates(gates);
            }
            // what an earlier start left is on the disk: the thread's work
            Phase::Off if gates.any() => self.start(),
            _ => {}
        }
    }

    fn set_gates(&mut self, gates: Gates) {
        self.gates = gates;
        let mut flags = WATCH;
        if gates.listed {
            // the list's entries end with a day (UTC)
            let now = clock::up_ms();
            let today = clock::wall(now).rem_euclid(DAY as i64) as u64;
            crate::set_next_read(now + DAY - today);
        }
        if gates.usage {
            flags |= USAGE;
        } else {
            self.counters.reset();
        }
        if gates.errors {
            flags |= ERRORS | CRASHES;
        }
        if gates.detail {
            flags |= DETAIL;
        }
        self.set_flags(flags);
    }

    fn identify(&mut self) {
        if self.phase != Phase::On || !self.gates.usage {
            return;
        }
        let Some(state) = self.state.as_ref() else {
            return;
        };
        if state.user.is_none() || state.identified {
            return;
        }
        let anonymous = state.anonymous_id.clone();
        let queued = self.emit(Draft {
            name: "$identify",
            properties: object(json!({ "$anon_distinct_id": anonymous })),
            up: clock::up_ms(),
            minor: false,
        });
        if queued && let Some(state) = &mut self.state {
            state.identified = true;
            self.save_state = true;
        }
    }

    /// The whole event, as the batch holds it.
    fn line(&self, draft: &Draft, run: Option<&Record>) -> Option<String> {
        let options = self.options.as_ref()?;
        let state = self.state.as_ref()?;
        let software = run.map_or_else(|| (options.software_rendering)(), |r| r.software);
        let version = run.map_or(options.app_version, |r| r.version.as_str());
        let time = run.map_or_else(|| clock::wall(draft.up), |r| r.time);
        let mut properties = draft.properties.clone();
        for (name, value) in [
            ("app", json!(options.app.name())),
            ("environment", json!("production")),
            ("platform", json!(std::env::consts::OS)),
            ("locale", json!(self.locale)),
            ("app_version", json!(version)),
        ] {
            properties.insert(name.into(), value);
        }
        if options.app == App::Neo {
            let renderer = if software { "software" } else { "gpu" };
            properties.insert("renderer".into(), json!(renderer));
        }
        if let Some(pc) = &self.pc {
            properties.extend(pc.clone());
        }
        if let Some(window) = (options.window)() {
            window.add_to(&mut properties);
        }
        if state.user.is_none() {
            properties.insert("$process_person_profile".into(), json!(false));
        }
        serde_json::to_string(&json!({
            // a request that timed out may have arrived: PostHog drops the copy
            "uuid": uuid::Uuid::new_v4().to_string(),
            "event": draft.name,
            "distinct_id": state.user.as_ref().unwrap_or(&state.anonymous_id),
            "properties": properties,
            "timestamp": clock::iso(time),
        }))
        .ok()
    }

    /// Queues an event (or keeps it until the settings are read). False when
    /// it was dropped.
    fn emit(&mut self, draft: Draft) -> bool {
        // what the click led to comes after it
        self.release_click();
        match self.phase {
            Phase::Idle | Phase::Off => false,
            Phase::Pending => {
                let errors = self.drafts.iter().filter(|d| d.is_error()).count();
                let room = self.drafts.len() < MAX_DRAFTS
                    && (!draft.is_error() || errors < CAPS.errors as usize);
                if room {
                    self.drafts.push(draft);
                }
                room
            }
            Phase::On => {
                if draft.minor && !draft.is_error() && !self.gates.detail {
                    return false;
                }
                let Some(text) = self.line(&draft, None) else {
                    return false;
                };
                self.push(text, draft.is_error(), draft.minor)
            }
        }
    }

    fn emit_drafts(&mut self, drafts: Vec<Draft>) {
        // the daily one first: a backlog can use up today's cap
        let today = clock::today();
        if let Some(daily) = self.daily.take()
            && self.state.as_ref().is_some_and(|s| s.active_day != today)
            && self.emit(daily)
            && let Some(state) = &mut self.state
        {
            state.active_day = today;
            self.save_state = true;
        }
        for draft in drafts {
            self.emit(draft);
        }
    }

    /// One event into the queue, if its gate and today's cap let it.
    fn push(&mut self, text: String, error: bool, minor: bool) -> bool {
        if self.is_debug() {
            eprintln!("analytics: {text}");
            return true;
        }
        let gate = if error {
            self.gates.errors
        } else {
            self.gates.usage
        };
        if !gate || !self.within_cap(error, minor) {
            return false;
        }
        self.save_state = true;
        self.queue_line(text, error);
        let now = clock::up_ms();
        if self
            .last_send
            .is_none_or(|at| now.saturating_sub(at) >= SEND_EVERY)
            || self.queue.len() >= SEND_AT
        {
            self.send = true;
        }
        true
    }

    /// Counts one more event of today.
    fn within_cap(&mut self, error: bool, minor: bool) -> bool {
        let Some(state) = &mut self.state else {
            return false;
        };
        let today = clock::today();
        if today > state.day {
            state.events = 0;
            state.errors = 0;
        }
        // a clock that moved back doesn't give a second allowance, and one
        // that was years ahead doesn't hold the counts until then
        self.save_state |= state.day != today;
        state.day = today;
        let caps = if self.gates.listed { LISTED_CAPS } else { CAPS };
        let (count, cap) = match (error, minor) {
            (true, true) => (&mut state.errors, caps.logged),
            (true, false) => (&mut state.errors, caps.errors),
            (false, true) => (&mut state.events, caps.detail),
            (false, false) => (&mut state.events, caps.events),
        };
        let room = *count < cap;
        if room {
            *count += 1;
        }
        room
    }

    fn queue_line(&mut self, text: String, error: bool) {
        self.sequence += 1;
        self.queue_bytes += text.len() + 1;
        self.queue.push_back(Line {
            sequence: self.sequence,
            error,
            text: text.into(),
        });
        while self.queue.len() > MAX_QUEUE || self.queue_bytes > MAX_QUEUE_BYTES {
            let Some(oldest) = self.queue.pop_front() else {
                break;
            };
            self.queue_bytes -= oldest.text.len() + 1;
        }
        self.save_queue = true;
    }

    fn unqueue(&mut self, sent: &[u64]) {
        self.queue.retain(|line| !sent.contains(&line.sequence));
        self.queue_bytes = self.queue.iter().map(|l| l.text.len() + 1).sum();
        self.save_queue = true;
    }

    /// The settings were read: what this install sends from now on.
    fn open(&mut self, gates: Gates, leftovers: Option<(String, String, String)>) {
        let was_on = self.phase == Phase::On;
        self.set_gates(gates);
        if let Some((queue, counters, crashes)) = leftovers {
            self.load(&queue, &counters, &crashes);
            self.remove_crashes = true;
        }
        // a share that shrank: what it no longer covers goes
        self.queue
            .retain(|l| if l.error { gates.errors } else { gates.usage });
        self.queue_bytes = self.queue.iter().map(|l| l.text.len() + 1).sum();
        self.save_queue = true;
        // the last session's summary is in the queue now
        self.save_counters = true;
        if !was_on {
            // what was counted until now is whoever's is signed in, not the
            // stored user's: not On yet, so none of it goes as theirs
            self.follow_user();
        }
        self.phase = Phase::On;
        self.follow_user();
        let drafts = std::mem::take(&mut self.drafts);
        self.emit_drafts(drafts);
        self.counters_saved = clock::up_ms();
        self.send = true;
    }

    /// The last run's queue, its summary, and its panics and crashes.
    fn load(&mut self, queue: &str, counters: &str, crashes: &str) {
        let head = |line| serde_json::from_str::<Head>(line).ok();
        for line in queue.lines() {
            if let Some(head) = head(line) {
                self.queue_line(line.to_string(), is_error(head.event));
            }
        }
        let summary = counters.trim();
        if head(summary).is_some() {
            self.push(summary.to_string(), false, false);
        }
        for record in crash::parse(crashes) {
            let draft = Draft {
                name: EXCEPTION,
                properties: object(json!({ "$exception_list": record.exception() })),
                up: 0,
                minor: false,
            };
            if let Some(text) = self.line(&draft, Some(&record)) {
                self.push(text, true, false);
            }
        }
    }

    /// Not sampled, switched off remotely, or nothing to go by.
    fn close(&mut self) {
        self.phase = Phase::Off;
        self.gates = Gates::default();
        self.drafts.clear();
        self.counters.reset();
        self.queue.clear();
        self.queue_bytes = 0;
        self.places = None;
        self.send = false;
        self.save_queue = false;
        self.save_counters = false;
        self.remove_crashes = false;
        self.set_flags(WATCH);
    }

    /// What has to be written, and marks it written.
    fn snapshot(&mut self) -> Snapshot {
        let mut snapshot = Snapshot {
            remove_crashes: std::mem::take(&mut self.remove_crashes),
            ..Snapshot::default()
        };
        if std::mem::take(&mut self.save_queue) {
            let mut text = String::with_capacity(self.queue_bytes);
            for line in &self.queue {
                text.push_str(&line.text);
                text.push('\n');
            }
            snapshot.queue = Some(text);
        }
        if std::mem::take(&mut self.save_counters) {
            let text = (!self.counters.is_empty())
                .then(|| self.line(&self.summary(), None))
                .flatten();
            snapshot.counters = Some(text.unwrap_or_default());
        }
        if std::mem::take(&mut self.save_state) {
            snapshot.state = self
                .state
                .as_ref()
                .and_then(|s| serde_json::to_string(s).ok());
        }
        snapshot
    }
}

// ---- the background thread -----------------------------------------------

enum Job {
    Wipe,
    ReadSettings,
    Save,
    Send,
}

/// Runs until there is nothing left to do.
fn work() {
    loop {
        let job = with(|engine| {
            // while the app quits, only what a finished request changed is
            // still written
            let job = if engine.wipe {
                Some(Job::Wipe)
            } else if engine.read_settings && !engine.quitting {
                Some(Job::ReadSettings)
            } else if engine.wants_save() {
                Some(Job::Save)
            } else if engine.wants_send() && !engine.quitting {
                Some(Job::Send)
            } else {
                None
            };
            engine.working = job.is_some();
            job
        })
        .flatten();
        match job {
            Some(Job::Wipe | Job::Save) => {
                save_files();
            }
            Some(Job::ReadSettings) => read_settings(),
            Some(Job::Send) => send(),
            None => break,
        }
    }
}

/// Writes what changed, or deletes everything after an opt-out. False when the
/// queue can't be written.
fn save_files() -> bool {
    let _disk = lock(&DISK);
    let Some((options, wipe, snapshot)) = with(|engine| {
        let options = engine.options.clone()?;
        let wipe = std::mem::take(&mut engine.wipe);
        // nothing is stored in debug mode
        let keeps = matches!(engine.phase, Phase::On | Phase::Off) && !options.debug;
        let snapshot = keeps.then(|| engine.snapshot());
        Some((options, wipe, snapshot))
    })
    .flatten() else {
        return true;
    };
    let files = Files::new(options.dir.clone());
    if wipe {
        files.wipe();
    }
    snapshot.is_none_or(|snapshot| files.save(&snapshot))
}

fn read_settings() {
    let Some((options, generation, known, said, was_on, knows_pc)) = with(|engine| {
        engine.read_settings = false;
        Some((
            engine.options.clone()?,
            engine.generation,
            engine.state.clone(),
            engine.user.clone(),
            engine.phase == Phase::On,
            engine.pc.is_some(),
        ))
    })
    .flatten() else {
        return;
    };
    let files = Files::new(options.dir.clone());
    let state = known.or_else(|| {
        let _disk = lock(&DISK);
        files.load_state()
    });
    let settings = state.as_ref().and_then(|_| {
        let client = (options.http_client)();
        settings::fetch(&client, &options.settings_url, options.app)
    });
    let gates = state
        .as_ref()
        .zip(settings.as_ref())
        .map(|(state, settings)| {
            let user = said.as_ref().unwrap_or(&state.user);
            settings.gates(state.bucket, user.as_deref())
        });
    let pc = (!knows_pc && gates.is_some_and(Gates::any)).then(|| (options.pc)().properties());
    let leftovers = match gates {
        Some(gates) if gates.any() && !was_on => {
            let _disk = lock(&DISK);
            Some(files.load_leftovers())
        }
        _ => None,
    };
    let _disk = lock(&DISK);
    let after = with(|engine| {
        if engine.generation != generation || engine.quitting {
            // switched off (or the app quits) meanwhile
            return After::Nothing;
        }
        if engine.user != said {
            // who is signed in changed meanwhile
            engine.read_settings = true;
            return After::Nothing;
        }
        engine.settings = settings;
        if pc.is_some() {
            engine.pc = pc;
        }
        if engine.state.is_none() {
            engine.state = state;
        }
        match gates {
            Some(gates) if gates.any() => {
                engine.open(gates, leftovers);
                After::Nothing
            }
            // not sampled: what an earlier, larger share left goes
            Some(_) => {
                engine.close();
                After::Forget
            }
            // unreachable: silent, but what was collected while it could be
            // read is kept
            None => {
                let kept = (engine.phase == Phase::On).then(|| {
                    if engine.gates.usage {
                        engine.flush_counters();
                    }
                    engine.snapshot()
                });
                engine.close();
                kept.map_or(After::Nothing, After::Save)
            }
        }
    });
    match after {
        Some(After::Forget) => files.remove_events(),
        Some(After::Save(snapshot)) => {
            files.save(&snapshot);
        }
        _ => {}
    }
}

/// What is left to do with the files once the settings are applied.
enum After {
    Nothing,
    Forget,
    Save(Snapshot),
}

fn send() {
    let Some((options, generation, lines)) = with(|engine| {
        engine.send = false;
        engine.last_send = Some(clock::up_ms());
        let lines: Vec<(u64, Arc<str>)> = engine
            .queue
            .iter()
            .map(|l| (l.sequence, l.text.clone()))
            .collect();
        // switched off meanwhile: nothing is left
        (!lines.is_empty()).then_some(())?;
        Some((engine.options.clone()?, engine.generation, lines))
    })
    .flatten() else {
        return;
    };
    let mut body = format!("{{\"api_key\":{},\"batch\":[", json!(options.token));
    for (i, (_, text)) in lines.iter().enumerate() {
        if i > 0 {
            body.push(',');
        }
        body.push_str(text);
    }
    body.push_str("]}");
    let url = format!("{}/batch/", options.host.trim_end_matches('/'));
    let status = (options.http_client)()
        .post(url)
        .timeout(SEND_TIMEOUT)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .ok()
        .map(|response| response.status());
    let done = status.is_some_and(|s| {
        // refused for good: sending it again can't help
        let refused = s.is_client_error() && s != reqwest::StatusCode::TOO_MANY_REQUESTS;
        s.is_success() || refused
    });
    with(|engine| {
        if engine.generation != generation {
            return;
        }
        if done {
            let sent: Vec<u64> = lines.iter().map(|(sequence, _)| *sequence).collect();
            engine.unqueue(&sent);
        } else {
            engine.send_failed = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Input;

    /// Its events stay in `drafts`.
    fn engine() -> Engine {
        let mut engine = Engine::new("en");
        engine.phase = Phase::Pending;
        engine
    }

    #[test]
    fn a_click_gets_the_detail_its_listener_adds() {
        let mut engine = engine();
        engine.hold_click(Click::new("modal_close", Input::Mouse), true);
        engine.add_detail("modal_close", "whats_new");
        // for a button that wasn't clicked
        engine.add_detail("home_tab", "hot");
        assert!(engine.drafts.is_empty());

        assert!(engine.release_click());
        assert!(!engine.release_click());
        assert_eq!(engine.drafts.len(), 1);
        assert_eq!(engine.drafts[0].name, "ui_click");
        assert_eq!(engine.drafts[0].properties["button"], "modal_close");
        assert_eq!(engine.drafts[0].properties["detail"], "whats_new");
    }

    #[test]
    fn what_a_click_leads_to_comes_after_it() {
        let mut engine = engine();
        engine.hold_click(Click::new("game_card", Input::Mouse), true);
        engine.emit(Draft {
            name: "$screen",
            properties: Map::new(),
            up: clock::up_ms(),
            minor: true,
        });
        engine.hold_click(Click::new("play", Input::Mouse), true);
        engine.hold_click(Click::new("back", Input::Mouse), true);
        engine.release_click();
        let sent: Vec<_> = engine
            .drafts
            .iter()
            .map(|d| {
                d.properties
                    .get("button")
                    .map_or(json!(d.name), Value::clone)
            })
            .collect();
        assert_eq!(sent, ["game_card", "$screen", "play", "back"]);
    }

    #[test]
    fn without_single_events_a_click_is_only_counted() {
        let mut engine = engine();
        engine.hold_click(Click::new("modal_close", Input::Mouse), false);
        engine.add_detail("modal_close", "whats_new");
        assert!(!engine.release_click());
        assert!(engine.drafts.is_empty());
        assert!(!engine.counters.is_empty());
    }
}
