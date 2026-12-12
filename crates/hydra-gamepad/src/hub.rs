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

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::backend::{default_backends, Backend, DeviceKey, SlotAllocator};
use crate::raw::{Gamepads, RawGamepad};

/// How often the controllers are read.
pub const SAMPLE_INTERVAL: Duration = Duration::from_millis(8);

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
}

struct Shared {
    start: Instant,
    state: Mutex<State>,
    wake_pending: AtomicBool,
    stop: AtomicBool,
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
}

/// The running sampler. Dropping it stops the thread and any rumble.
pub struct GamepadHub {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl GamepadHub {
    /// Starts sampling this platform's controllers.
    pub fn start() -> Self {
        Self::start_with(default_backends)
    }

    /// Starts sampling the backends `make` builds on the sampler thread
    /// (a backend does not have to be `Send`).
    pub fn start_with(make: impl FnOnce() -> Vec<Box<dyn Backend>> + Send + 'static) -> Self {
        let shared = Arc::new(Shared {
            start: Instant::now(),
            state: Mutex::new(State::default()),
            wake_pending: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        });
        let thread = std::thread::Builder::new()
            .name("gamepad-hub".into())
            .spawn({
                let shared = shared.clone();
                move || sampler(shared, make())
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
        self.shared.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn sampler(shared: Arc<Shared>, mut backends: Vec<Box<dyn Backend>>) {
    let mut slots = SlotAllocator::default();
    let mut devices: Vec<(DeviceKey, RawGamepad)> = Vec::new();
    // Slot -> when its rumble ends.
    let mut rumble_ends: Vec<(DeviceKey, u64)> = Vec::new();

    while !shared.stop.load(Ordering::Acquire) {
        devices.clear();
        for backend in &mut backends {
            backend.sample(&mut devices);
        }
        let sampled = slots.assign(std::mem::take(&mut devices));
        let now = shared.now_ms();

        let (changed, deadline_due, rumbles) = {
            let mut state = shared.state.lock().unwrap();
            let changed = sampled != state.gamepads;
            if changed {
                state.gamepads = sampled;
            }
            let deadline_due = state.wake_at.is_some_and(|deadline| deadline <= now);
            if deadline_due {
                state.wake_at = None;
            }
            (changed, deadline_due, std::mem::take(&mut state.rumbles))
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

        if changed || deadline_due {
            shared.wake();
        }

        std::thread::sleep(SAMPLE_INTERVAL);
    }

    for (key, _) in rumble_ends {
        for backend in &mut backends {
            backend.rumble(key, 0.0, 0.0);
        }
    }
}
