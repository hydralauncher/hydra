//! The machine's side of the metrics overlay. A reading is `None` when this
//! machine cannot give it: the overlay leaves that figure out.

mod collect;
mod cores;
#[cfg(any(target_os = "linux", test))]
mod gpu;
#[cfg(target_os = "linux")]
mod linux;
mod names;
#[cfg(not(any(target_os = "linux", windows)))]
mod other;
#[cfg(any(windows, test))]
mod pdh_instance;
#[cfg(any(windows, test))]
mod power_status;
#[cfg(any(target_os = "linux", test))]
mod sysfs;
#[cfg(windows)]
mod windows;

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use collect::Collector;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(not(any(target_os = "linux", windows)))]
use other as platform;
#[cfg(windows)]
use windows as platform;

const INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub cpu_name: Option<String>,
    /// The graphics card the load is of, where that is known.
    pub gpu_name: Option<String>,
    /// Whole-CPU load, 0 to 100.
    pub cpu_load: Option<f32>,
    /// Load per logical core, 0 to 100, in the system's core order.
    pub cores: Vec<f32>,
    /// How many of `cores`, counted from the start, are performance cores.
    /// `None` when every core is of one kind or the split is unknown.
    pub performance_cores: Option<usize>,
    /// Degrees Celsius.
    pub cpu_temperature: Option<f32>,
    /// Watts.
    pub cpu_power: Option<f32>,
    /// The fastest core's clock, in megahertz.
    pub cpu_clock: Option<u32>,
    /// Each core's clock in megahertz, alongside `cores`.
    pub core_clocks: Vec<u32>,
    /// Load of the busiest GPU, 0 to 100.
    pub gpu_load: Option<f32>,
    /// Degrees Celsius.
    pub gpu_temperature: Option<f32>,
    /// Watts.
    pub gpu_power: Option<f32>,
    /// Bytes of that GPU's own memory in use.
    pub gpu_memory_used: Option<u64>,
    /// Bytes.
    pub gpu_memory_total: Option<u64>,
    /// Bytes.
    pub memory_used: Option<u64>,
    /// Bytes.
    pub memory_total: Option<u64>,
    /// Bytes.
    pub swap_used: Option<u64>,
    pub battery: Option<Battery>,
    /// The fastest fan, in revolutions per minute.
    pub fan_rpm: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    /// 0 to 100.
    pub percent: f32,
    pub charging: bool,
    /// Watts leaving the battery (or entering it while charging).
    pub watts: Option<f32>,
    /// Minutes until empty; `None` while charging or unknown.
    pub minutes_left: Option<u32>,
}

/// Which readings the overlay needs: the sampler skips the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub cores: bool,
    pub power: bool,
    pub fan: bool,
    pub clocks: bool,
    /// The game's process, to read the graphics card it draws with.
    pub process: Option<u32>,
}

/// Samples the machine once a second on its own thread until dropped.
pub struct Sampler {
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    latest: Mutex<Reading>,
    wanted: Mutex<Wanted>,
    stopped: Mutex<bool>,
    wake: Condvar,
}

impl Sampler {
    pub fn start(wanted: Wanted) -> Self {
        let shared = Arc::new(Shared {
            wanted: Mutex::new(wanted),
            ..Shared::default()
        });
        let worker = Arc::clone(&shared);
        let spawned = thread::Builder::new()
            .name("perf-sampler".into())
            .spawn(move || run(&worker));
        if let Err(error) = spawned {
            log::warn!("the performance sampler thread did not start: {error}");
        }
        Self { shared }
    }

    pub fn set_wanted(&self, wanted: Wanted) {
        *lock(&self.shared.wanted) = wanted;
    }

    pub fn latest(&self) -> Reading {
        lock(&self.shared.latest).clone()
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        *lock(&self.shared.stopped) = true;
        self.shared.wake.notify_all();
    }
}

fn run(shared: &Shared) {
    let mut collector = Collector::new();
    loop {
        let wanted = *lock(&shared.wanted);
        let reading = collector.read(wanted);
        *lock(&shared.latest) = reading;
        let (stopped, _) = shared
            .wake
            .wait_timeout_while(lock(&shared.stopped), INTERVAL, |stopped| !*stopped)
            .unwrap_or_else(PoisonError::into_inner);
        if *stopped {
            return;
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn samples_and_stops_when_dropped() {
        let sampler = Sampler::start(Wanted::default());
        let shared = Arc::clone(&sampler.shared);
        let deadline = Instant::now() + Duration::from_secs(10);
        while sampler.latest().memory_total.is_none() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(sampler.latest().memory_total.is_some());
        drop(sampler);
        while Arc::strong_count(&shared) > 1 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(Arc::strong_count(&shared), 1);
    }
}
