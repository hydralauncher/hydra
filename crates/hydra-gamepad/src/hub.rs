//! The sampler thread.
//!
//! [`GamepadHub`] holds the latest sample of the controllers: its thread
//! samples the backends every [`SAMPLE_INTERVAL`] and
//! [`GamepadHub::gamepads`] returns that sample.
//!
//! A window does not have to poll on a timer: the hub calls the waker it was
//! given when the sample changed, and at the time asked for with
//! [`GamepadHub::wake_at`] (the next repeat or hold deadline). One wake is
//! pending at most until the window reads the sample.
//!
//! An app keeps one hub and changes its [`Pace`]: a window the controller
//! drives samples at full speed, an app that only waits for a controller or
//! its Guide button samples slowly and is woken for those two alone, and a
//! hub nobody needs closes the controllers and sleeps.
//! [`GamepadHub::take_events`] gives the connections and Guide presses with
//! the time they were sampled, whatever the pace.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::backend::{default_backends, Backend, DeviceKey, SlotAllocator};
use crate::raw::{Gamepads, RawGamepad};

/// How often the controllers are read.
pub const SAMPLE_INTERVAL: Duration = Duration::from_millis(8);
/// [`Pace::Watch`] with a controller connected, for its Guide button: short
/// enough to see a quick press.
const WATCH_GUIDE_INTERVAL: Duration = Duration::from_millis(30);
/// [`Pace::Watch`] with nothing to read: only a new controller matters.
const WATCH_CONNECT_INTERVAL: Duration = Duration::from_millis(500);
/// The Guide button in the W3C standard layout.
const GUIDE_BUTTON: usize = 16;

/// How the sampler works.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Pace {
    /// Every [`SAMPLE_INTERVAL`], a wake on any change.
    #[default]
    Full,
    /// Slowly, a wake only when a controller connects or disconnects, or
    /// (`guide`) when a Guide button goes down or up.
    Watch { guide: bool },
    /// The controllers are closed and the thread sleeps until the pace
    /// changes.
    Off,
}

/// What [`GamepadHub::take_events`] tells, at `at` on the hub's clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HubEvent {
    pub at: u64,
    pub kind: HubEventKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubEventKind {
    /// The hub opened the controllers (its start, or the end of
    /// [`Pace::Off`]): those that connect right after were already there.
    Listening,
    Connected {
        index: usize,
        id: String,
    },
    Disconnected {
        index: usize,
    },
    Guide {
        index: usize,
        pressed: bool,
    },
}

type Waker = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Clone, Copy)]
struct RumbleRequest {
    index: usize,
    duration_ms: u64,
    weak: f64,
    strong: f64,
}

#[derive(Default)]
struct State {
    gamepads: Gamepads,
    waker: Option<Waker>,
    wake_at: Option<u64>,
    rumbles: Vec<RumbleRequest>,
    pace: Pace,
    events: Vec<HubEvent>,
}

struct Shared {
    start: Instant,
    state: Mutex<State>,
    wake_pending: AtomicBool,
    stop: AtomicBool,
    /// The pace changed or the hub stops: ends a slow sleep.
    changed: Condvar,
}

impl Shared {
    fn now_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn wake(&self) {
        let Some(waker) = self.state.lock().unwrap().waker.clone() else {
            return;
        };
        if self.wake_pending.swap(true, Ordering::AcqRel) {
            return;
        }
        waker();
    }

    /// Sleeps until the next sample. The slow sleeps end early when the pace
    /// changes; the full pace keeps `thread::sleep`, which is precise.
    fn sleep(&self, pace: Pace, interval: Duration) {
        if pace == Pace::Full {
            std::thread::sleep(interval);
            return;
        }
        let state = self.state.lock().unwrap();
        let _state = self.changed.wait_timeout_while(state, interval, |state| {
            state.pace == pace && !self.stop.load(Ordering::Acquire)
        });
    }

    /// Sleeps until the pace is not [`Pace::Off`] or the hub stops.
    fn sleep_while_off(&self) {
        let state = self.state.lock().unwrap();
        let _state = self.changed.wait_while(state, |state| {
            state.pace == Pace::Off && !self.stop.load(Ordering::Acquire)
        });
    }
}

/// The running sampler. Dropping it stops the thread and any rumble.
pub struct GamepadHub {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl GamepadHub {
    /// Starts sampling this platform's controllers.
    pub fn start(pace: Pace) -> Self {
        Self::start_with(pace, default_backends)
    }

    /// Starts sampling the backends `make` builds on the sampler thread
    /// (a backend does not have to be `Send`), again after each
    /// [`Pace::Off`].
    pub fn start_with(
        pace: Pace,
        make: impl FnMut() -> Vec<Box<dyn Backend>> + Send + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            start: Instant::now(),
            state: Mutex::new(State {
                pace,
                ..State::default()
            }),
            wake_pending: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            changed: Condvar::new(),
        });
        let thread = std::thread::Builder::new()
            .name("gamepad-hub".into())
            .spawn({
                let shared = shared.clone();
                move || sampler(shared, make)
            })
            .expect("the gamepad sampler thread");
        Self {
            shared,
            thread: Some(thread),
        }
    }

    /// The hub's clock in milliseconds: the `now` to give the service.
    pub fn now_ms(&self) -> u64 {
        self.shared.now_ms()
    }

    /// The latest sample. Reading it re-arms the waker.
    pub fn gamepads(&self) -> Gamepads {
        self.shared.wake_pending.store(false, Ordering::Release);
        self.shared.state.lock().unwrap().gamepads.clone()
    }

    /// The connections and Guide presses since the last call, oldest first.
    /// Reading them re-arms the waker.
    pub fn take_events(&self) -> Vec<HubEvent> {
        self.shared.wake_pending.store(false, Ordering::Release);
        std::mem::take(&mut self.shared.state.lock().unwrap().events)
    }

    /// Changes how the sampler works, at once.
    pub fn set_pace(&self, pace: Pace) {
        self.shared.state.lock().unwrap().pace = pace;
        self.shared.changed.notify_all();
    }

    /// Calls the waker now: a new reader wants the current sample.
    pub fn wake(&self) {
        self.shared.wake();
    }

    /// Sets what the sampler thread calls (from its own thread) when there
    /// is something to read. It should only schedule work on the UI thread.
    pub fn set_waker(&self, waker: impl Fn() + Send + Sync + 'static) {
        self.shared.state.lock().unwrap().waker = Some(Arc::new(waker));
        self.shared.wake();
    }

    /// Asks for a wake at `deadline_ms` on the hub's clock (`None` cancels):
    /// the next repeat or hold timer.
    pub fn wake_at(&self, deadline_ms: Option<u64>) {
        self.shared.state.lock().unwrap().wake_at = deadline_ms;
    }

    /// Rumbles the controller in slot `index`: both motors (`weak`,
    /// `strong`) for `duration_ms`, then off. A new effect replaces the one
    /// playing.
    pub fn vibrate(&self, index: usize, duration_ms: u64, weak: f64, strong: f64) {
        self.shared
            .state
            .lock()
            .unwrap()
            .rumbles
            .push(RumbleRequest {
                index,
                duration_ms,
                weak: weak.clamp(0.0, 1.0),
                strong: strong.clamp(0.0, 1.0),
            });
    }
}

impl Drop for GamepadHub {
    fn drop(&mut self) {
        {
            // under the lock, so a sampler about to sleep sees it
            let _state = self.shared.state.lock().unwrap();
            self.shared.stop.store(true, Ordering::Release);
        }
        self.shared.changed.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The connections and Guide buttons of the last sample, to tell the events
/// of the next one.
#[derive(Default)]
struct Watched(BTreeMap<usize, bool>);

impl Watched {
    fn events(&mut self, gamepads: &Gamepads) -> Vec<HubEventKind> {
        let mut events: Vec<HubEventKind> = Vec::new();
        self.0.retain(|index, _| {
            let connected = gamepads.contains_key(index);
            if !connected {
                events.push(HubEventKind::Disconnected { index: *index });
            }
            connected
        });
        for (&index, gamepad) in gamepads {
            let pressed = gamepad.buttons.get(GUIDE_BUTTON).is_some_and(|b| b.pressed);
            let was_pressed = self.0.insert(index, pressed);
            if was_pressed.is_none() {
                events.push(HubEventKind::Connected {
                    index,
                    id: gamepad.id.clone(),
                });
            }
            if pressed != was_pressed.unwrap_or(false) {
                events.push(HubEventKind::Guide { index, pressed });
            }
        }
        events
    }
}

/// The time to the next sample.
fn interval(pace: Pace, connected: bool) -> Duration {
    match pace {
        Pace::Watch { guide: true } if connected => WATCH_GUIDE_INTERVAL,
        Pace::Watch { .. } => WATCH_CONNECT_INTERVAL,
        Pace::Full | Pace::Off => SAMPLE_INTERVAL,
    }
}

/// Whether what a sample brought wakes the window.
fn wakes(pace: Pace, changed: bool, deadline_due: bool, events: &[HubEventKind]) -> bool {
    match pace {
        Pace::Full => changed || deadline_due,
        Pace::Watch { guide } => events.iter().any(|event| match event {
            HubEventKind::Guide { .. } => guide,
            HubEventKind::Connected { .. } | HubEventKind::Disconnected { .. } => true,
            HubEventKind::Listening => false,
        }),
        Pace::Off => false,
    }
}

fn sampler(shared: Arc<Shared>, mut make: impl FnMut() -> Vec<Box<dyn Backend>>) {
    let mut slots = SlotAllocator::default();
    let mut watched = Watched::default();
    while !shared.stop.load(Ordering::Acquire) {
        shared.sleep_while_off();
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        sample_until_off(&shared, make(), &mut slots, &mut watched);
        // the controllers are closed: nobody reads a stale sample
        slots.assign(Vec::new());
        watched = Watched::default();
        let mut state = shared.state.lock().unwrap();
        state.gamepads = Gamepads::default();
        state.events.clear();
        state.wake_at = None;
    }
}

fn sample_until_off(
    shared: &Shared,
    mut backends: Vec<Box<dyn Backend>>,
    slots: &mut SlotAllocator,
    watched: &mut Watched,
) {
    let mut devices: Vec<(DeviceKey, RawGamepad)> = Vec::new();
    // Slot -> when its rumble ends.
    let mut rumble_ends: Vec<(DeviceKey, u64)> = Vec::new();
    let mut applied: Option<Pace> = None;
    shared.state.lock().unwrap().events.push(HubEvent {
        at: shared.now_ms(),
        kind: HubEventKind::Listening,
    });

    while !shared.stop.load(Ordering::Acquire) {
        let pace = shared.state.lock().unwrap().pace;
        if pace == Pace::Off {
            break;
        }
        if applied != Some(pace) {
            applied = Some(pace);
            for backend in &mut backends {
                backend.set_background(pace != Pace::Full);
            }
        }
        devices.clear();
        for backend in &mut backends {
            backend.sample(&mut devices);
        }
        let sampled = slots.assign(std::mem::take(&mut devices));
        let connected = !sampled.is_empty();
        let now = shared.now_ms();

        let (wake, rumbles) = {
            let mut state = shared.state.lock().unwrap();
            let changed = sampled != state.gamepads;
            let events = if changed {
                watched.events(&sampled)
            } else {
                Vec::new()
            };
            if changed {
                state.gamepads = sampled;
            }
            let deadline_due = state.wake_at.is_some_and(|deadline| deadline <= now);
            if deadline_due {
                state.wake_at = None;
            }
            let wake = wakes(pace, changed, deadline_due, &events);
            state
                .events
                .extend(events.into_iter().map(|kind| HubEvent { at: now, kind }));
            (wake, std::mem::take(&mut state.rumbles))
        };

        for request in rumbles {
            let Some(key) = slots.device(request.index) else {
                continue;
            };
            if backends
                .iter_mut()
                .any(|backend| backend.rumble(key, request.weak, request.strong))
            {
                rumble_ends.retain(|(device, _)| *device != key);
                rumble_ends.push((key, now + request.duration_ms));
            }
        }
        rumble_ends.retain(|(key, end)| {
            if *end > now {
                return true;
            }
            for backend in &mut backends {
                backend.rumble(*key, 0.0, 0.0);
            }
            false
        });

        if wake {
            shared.wake();
        }

        // a rumble still playing ends on time
        let pace_now = if rumble_ends.is_empty() {
            pace
        } else {
            Pace::Full
        };
        shared.sleep(pace_now, interval(pace_now, connected));
    }

    for (key, _) in rumble_ends {
        for backend in &mut backends {
            backend.rumble(key, 0.0, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw::RawButton;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;

    type Pads = Arc<Mutex<Vec<(u64, RawGamepad)>>>;

    struct Fake(Pads, Arc<AtomicUsize>);

    impl Backend for Fake {
        fn sample(&mut self, out: &mut Vec<(DeviceKey, RawGamepad)>) {
            self.1.fetch_add(1, Ordering::Relaxed);
            out.extend(
                self.0
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|(key, pad)| (DeviceKey::Other(*key), pad.clone())),
            );
        }

        fn rumble(&mut self, _: DeviceKey, _: f64, _: f64) -> bool {
            false
        }
    }

    fn pad() -> RawGamepad {
        RawGamepad {
            id: "Pad (STANDARD GAMEPAD Vendor: 045e Product: 0b12)".into(),
            mapping: "standard",
            buttons: vec![RawButton::default(); 17],
            axes: vec![0.0; 4],
            can_vibrate: false,
        }
    }

    struct Rig {
        hub: GamepadHub,
        pads: Pads,
        samples: Arc<AtomicUsize>,
        opened: Arc<AtomicUsize>,
        wakes: mpsc::Receiver<()>,
    }

    fn rig(pace: Pace, connected: Vec<(u64, RawGamepad)>) -> Rig {
        let pads: Pads = Arc::new(Mutex::new(connected));
        let samples = Arc::new(AtomicUsize::new(0));
        let opened = Arc::new(AtomicUsize::new(0));
        let hub = GamepadHub::start_with(pace, {
            let (pads, samples, opened) = (pads.clone(), samples.clone(), opened.clone());
            move || {
                opened.fetch_add(1, Ordering::Relaxed);
                vec![Box::new(Fake(pads.clone(), samples.clone())) as Box<dyn Backend>]
            }
        });
        let (tx, wakes) = mpsc::channel();
        let tx = Mutex::new(tx);
        hub.set_waker(move || {
            let _ = tx.lock().unwrap().send(());
        });
        // the wake `set_waker` itself sends, read as a window does
        wakes.recv().unwrap();
        hub.gamepads();
        Rig {
            hub,
            pads,
            samples,
            opened,
            wakes,
        }
    }

    impl Rig {
        fn woken(&self) -> bool {
            self.wakes.recv_timeout(Duration::from_secs(5)).is_ok()
        }

        fn quiet(&self, ms: u64) -> bool {
            self.wakes.recv_timeout(Duration::from_millis(ms)).is_err()
        }

        fn kinds(&self) -> Vec<HubEventKind> {
            self.hub.take_events().into_iter().map(|e| e.kind).collect()
        }

        /// The first `count` events, whether or not a wake was still pending
        /// when they came.
        fn first(&self, count: usize) -> Vec<HubEventKind> {
            let started = Instant::now();
            let mut kinds = Vec::new();
            while kinds.len() < count && started.elapsed() < Duration::from_secs(5) {
                kinds.extend(self.kinds());
                std::thread::sleep(Duration::from_millis(5));
            }
            while self.wakes.try_recv().is_ok() {}
            kinds
        }
    }

    #[test]
    fn watching_wakes_for_connections_and_guide_but_not_for_other_input() {
        let rig = rig(Pace::Watch { guide: true }, Vec::new());
        assert_eq!(rig.first(1), [HubEventKind::Listening]);
        rig.pads.lock().unwrap().push((1, pad()));
        assert!(rig.woken());
        assert!(matches!(
            rig.kinds()[..],
            [HubEventKind::Connected { index: 0, .. }]
        ));

        rig.pads.lock().unwrap()[0].1.axes[0] = 0.4;
        rig.pads.lock().unwrap()[0].1.buttons[0] = RawButton::digital(true);
        assert!(rig.quiet(200));
        // a reader still gets them
        assert_eq!(rig.hub.gamepads()[&0].axes[0], 0.4);

        rig.pads.lock().unwrap()[0].1.buttons[GUIDE_BUTTON] = RawButton::digital(true);
        assert!(rig.woken());
        assert_eq!(
            rig.kinds(),
            [HubEventKind::Guide {
                index: 0,
                pressed: true
            }]
        );

        rig.pads.lock().unwrap().clear();
        assert!(rig.woken());
        assert_eq!(rig.kinds(), [HubEventKind::Disconnected { index: 0 }]);
    }

    #[test]
    fn watching_connections_only_ignores_guide_and_samples_slowly() {
        let rig = rig(Pace::Watch { guide: false }, vec![(1, pad())]);
        assert_eq!(rig.first(2).len(), 2);
        rig.pads.lock().unwrap()[0].1.buttons[GUIDE_BUTTON] = RawButton::digital(true);
        let before = rig.samples.load(Ordering::Relaxed);
        assert!(rig.quiet(900));
        assert!(rig.samples.load(Ordering::Relaxed) - before <= 3);
    }

    #[test]
    fn off_closes_the_controllers_and_the_next_pace_opens_them_again() {
        let rig = rig(Pace::Off, vec![(1, pad())]);
        assert!(rig.quiet(100));
        assert!(rig.kinds().is_empty());
        assert_eq!(rig.opened.load(Ordering::Relaxed), 0);

        rig.hub.set_pace(Pace::Full);
        assert!(rig.woken());
        assert_eq!(rig.opened.load(Ordering::Relaxed), 1);
        assert!(matches!(
            rig.kinds()[..],
            [HubEventKind::Listening, HubEventKind::Connected { .. }]
        ));

        rig.hub.set_pace(Pace::Off);
        while !rig.hub.gamepads().is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
        let before = rig.samples.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(rig.samples.load(Ordering::Relaxed), before);

        rig.hub.set_pace(Pace::Watch { guide: true });
        assert!(rig.woken());
        assert_eq!(rig.opened.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_slow_or_sleeping_hub_stops_at_once() {
        for pace in [Pace::Watch { guide: false }, Pace::Off] {
            let rig = rig(pace, Vec::new());
            std::thread::sleep(Duration::from_millis(50));
            let started = Instant::now();
            drop(rig.hub);
            assert!(started.elapsed() < Duration::from_millis(250), "{pace:?}");
        }
    }
}
