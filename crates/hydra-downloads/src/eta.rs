//! The time a download still needs, from its average speed over the last
//! seconds: the instant speed jumps around, and a torrent that only trades
//! protocol messages would need centuries at it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(30);
/// Less history than this says little: the instant speed stands in.
const MIN_HISTORY: Duration = Duration::from_secs(5);
/// Samples this far apart say nothing about the speed now (the PC slept).
const MAX_GAP: Duration = Duration::from_secs(15);
/// Past this an estimate means nothing.
const LONGEST_MS: f64 = 30.0 * 24.0 * 60.0 * 60.0 * 1000.0;

/// `time_remaining` of a download that got nothing for a whole window.
pub const STALLED: f64 = f64::INFINITY;
/// `time_remaining` while there is no estimate.
pub const UNKNOWN: f64 = -1.0;

/// How to show a `time_remaining`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Eta {
    Unknown,
    /// Milliseconds
    In(i64),
    VeryLong,
    Stalled,
}

impl Eta {
    pub fn from_ms(time_remaining: f64) -> Self {
        match time_remaining {
            ms if ms == STALLED => Eta::Stalled,
            ms if ms > LONGEST_MS => Eta::VeryLong,
            ms if ms > 0.0 => Eta::In(ms as i64),
            _ => Eta::Unknown,
        }
    }
}

fn at_speed(remaining: f64, bytes_per_second: f64) -> f64 {
    if bytes_per_second > 0.0 {
        remaining / bytes_per_second * 1000.0
    } else {
        UNKNOWN
    }
}

/// The active download's recent byte counts.
#[derive(Default)]
pub struct Meter {
    id: String,
    samples: VecDeque<(Instant, f64)>,
}

impl Meter {
    /// Forgets the past: a download starts or resumes.
    pub fn reset(&mut self) {
        self.samples.clear();
    }

    /// Milliseconds left for download `id`, [`UNKNOWN`] or [`STALLED`].
    /// `speed` is its instant speed in bytes per second.
    pub fn update(&mut self, id: &str, total: f64, completed: f64, speed: f64) -> f64 {
        self.update_at(Instant::now(), id, total, completed, speed)
    }

    fn update_at(&mut self, now: Instant, id: &str, total: f64, completed: f64, speed: f64) -> f64 {
        let another_run = self.id != id
            || self
                .samples
                .back()
                .is_some_and(|(at, bytes)| completed < *bytes || now - *at > MAX_GAP);
        if another_run {
            self.id = id.to_string();
            self.samples.clear();
        }
        self.samples.push_back((now, completed));
        // one sample as old as the window stays, so the history covers it
        while self.samples.len() > 2 && now - self.samples[1].0 >= WINDOW {
            self.samples.pop_front();
        }
        let remaining = total - completed;
        if total <= 0.0 || remaining < 0.0 {
            return UNKNOWN;
        }
        let (first, bytes) = self.samples[0];
        let history = now - first;
        if history < MIN_HISTORY {
            return at_speed(remaining, speed);
        }
        let gained = completed - bytes;
        if gained <= 0.0 && history >= WINDOW && remaining > 0.0 {
            return STALLED;
        }
        at_speed(remaining, gained / history.as_secs_f64())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: f64 = 1e9;

    /// Feeds one byte count every 2 seconds; the last answer.
    fn run(meter: &mut Meter, start: Instant, counts: impl IntoIterator<Item = f64>) -> f64 {
        let mut last = UNKNOWN;
        for (i, bytes) in counts.into_iter().enumerate() {
            let at = start + Duration::from_secs(2 * i as u64);
            last = meter.update_at(at, "a", 60.0 * GB, bytes, 1.0);
        }
        last
    }

    #[test]
    fn averages_the_window() {
        // bursts: 20 MB every other sample is 5 MB/s
        let counts = (0..40).map(|i| f64::from(i / 2) * 20e6);
        let left = run(&mut Meter::default(), Instant::now(), counts);
        let expected = (60.0 * GB - 19.0 * 20e6) / 5e6 * 1000.0;
        assert!((left / expected - 1.0).abs() < 0.1, "{left} {expected}");
    }

    #[test]
    fn no_bytes_for_a_window_is_stalled() {
        let mut meter = Meter::default();
        let start = Instant::now();
        assert_eq!(run(&mut meter, start, vec![GB; 8]), UNKNOWN);
        let mut meter = Meter::default();
        assert_eq!(run(&mut meter, start, vec![GB; 20]), STALLED);
        assert_eq!(Eta::from_ms(STALLED), Eta::Stalled);
    }

    #[test]
    fn a_new_run_forgets_the_old_one() {
        let mut meter = Meter::default();
        let start = Instant::now();
        run(&mut meter, start, vec![GB; 20]);
        let later = start + Duration::from_secs(600);
        // back from a pause, another game, a restart from zero
        for (id, bytes) in [("a", GB), ("b", GB), ("b", 0.0)] {
            let left = meter.update_at(later, id, 2.0 * GB, bytes, GB);
            assert_eq!(left, (2.0 * GB - bytes) / GB * 1000.0);
        }
    }

    #[test]
    fn a_short_pause_does_not_count() {
        let mut meter = Meter::default();
        let start = Instant::now();
        run(&mut meter, start, (0..20).map(|i| f64::from(i) * 20e6));
        meter.reset();
        let resumed = start + Duration::from_secs(48);
        let left = run(&mut meter, resumed, (20..30).map(|i| f64::from(i) * 20e6));
        assert_eq!(left, (60.0 * GB - 29.0 * 20e6) / 10e6 * 1000.0);
    }

    #[test]
    fn absurd_estimates_are_very_long() {
        let century = 100.0 * 365.0 * 86_400_000.0;
        assert_eq!(Eta::from_ms(4.0 * century), Eta::VeryLong);
        assert_eq!(Eta::from_ms(86_400_000.0), Eta::In(86_400_000));
        assert_eq!(Eta::from_ms(UNKNOWN), Eta::Unknown);
        assert_eq!(Eta::from_ms(0.0), Eta::Unknown);
    }
}
