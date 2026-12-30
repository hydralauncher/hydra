//! Frame pacing of a game, from the time between its presents.

use std::collections::VecDeque;

const MICROS_PER_SECOND: u64 = 1_000_000;
const MICROS_PER_MILLI: f32 = 1000.0;
const MILLIS_PER_SECOND: f32 = 1000.0;
/// How much of the game's past the range and the spikes cover.
const WINDOW_US: u64 = 10 * MICROS_PER_SECOND;
/// How much of it the lows cover: enough for the slowest 0.1% at 30 fps to
/// be a frame.
const LOWS_US: u64 = 60 * MICROS_PER_SECOND;
/// The frame rate shown is the mean over this much.
const RATE_US: u64 = MICROS_PER_SECOND;
/// A frame this many times longer than the window's median is a spike.
const SPIKE_RATIO: f32 = 1.5;
/// Frames needed before a percentile says anything: a hundred per frame in
/// the slowest share.
const FRAMES_FOR_1_PERCENT: usize = 100;
const FRAMES_FOR_01_PERCENT: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    /// Frames per second over the last second.
    pub fps: f32,
    /// Mean frame time over the last second, in milliseconds.
    pub frame_ms: f32,
    /// The mean frame rate of the slowest 1% of the last minute's frames.
    pub low_1: Option<f32>,
    /// The mean frame rate of the slowest 0.1% of the last minute's frames.
    pub low_01: Option<f32>,
    pub min_ms: f32,
    pub max_ms: f32,
    /// Frames of the window longer than `spike_ms`.
    pub spikes: usize,
    pub spike_ms: f32,
}

#[derive(Default)]
pub struct Pacing {
    frames: VecDeque<u32>,
    total_us: u64,
}

impl Pacing {
    pub fn clear(&mut self) {
        self.frames.clear();
        self.total_us = 0;
    }

    /// One more frame, `micros` after the one before it.
    pub fn push(&mut self, micros: u32) {
        self.frames.push_back(micros);
        self.total_us += u64::from(micros);
        while self.total_us > LOWS_US && self.frames.len() > 1 {
            if let Some(oldest) = self.frames.pop_front() {
                self.total_us -= u64::from(oldest);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn summary(&self) -> Option<Summary> {
        let (mut recent, mut recent_us) = (0u32, 0u64);
        for micros in self.frames.iter().rev() {
            recent += 1;
            recent_us += u64::from(*micros);
            if recent_us >= RATE_US {
                break;
            }
        }
        if recent_us == 0 {
            return None;
        }
        let mut all: Vec<u32> = self.frames.iter().copied().collect();
        let mut window_us = 0;
        let window = all
            .iter()
            .rev()
            .take_while(|micros| {
                window_us += u64::from(**micros);
                window_us <= WINDOW_US
            })
            .count()
            .max(1);
        let mut sorted = all[all.len() - window..].to_vec();
        sorted.sort_unstable();
        all.sort_unstable();
        let millis = |micros: u32| micros as f32 / MICROS_PER_MILLI;
        let slowest = |share: usize, needed: usize| {
            (all.len() >= needed).then(|| {
                let frames = (all.len() / share).max(1);
                let micros: u64 = all.iter().rev().take(frames).map(|t| u64::from(*t)).sum();
                MILLIS_PER_SECOND * MICROS_PER_MILLI * frames as f32 / micros as f32
            })
        };
        let spike_ms = millis(sorted[sorted.len() / 2]) * SPIKE_RATIO;
        Some(Summary {
            fps: recent as f32 * MICROS_PER_SECOND as f32 / recent_us as f32,
            frame_ms: recent_us as f32 / MICROS_PER_MILLI / recent as f32,
            low_1: slowest(100, FRAMES_FOR_1_PERCENT),
            low_01: slowest(1000, FRAMES_FOR_01_PERCENT),
            min_ms: millis(sorted[0]),
            max_ms: millis(sorted[sorted.len() - 1]),
            spikes: sorted
                .iter()
                .rev()
                .take_while(|micros| millis(**micros) > spike_ms)
                .count(),
            spike_ms,
        })
    }

    /// The last `count` frame times, in milliseconds, oldest first. `None`
    /// at the start where the game has not drawn that many frames.
    pub fn recent(&self, count: usize) -> Vec<Option<f32>> {
        let held = self.frames.len().min(count);
        let mut recent = vec![None; count - held];
        recent.extend(
            self.frames
                .iter()
                .skip(self.frames.len() - held)
                .map(|micros| Some(*micros as f32 / MICROS_PER_MILLI)),
        );
        recent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME_60: u32 = 16_667;

    fn steady(frames: usize, micros: u32) -> Pacing {
        let mut pacing = Pacing::default();
        for _ in 0..frames {
            pacing.push(micros);
        }
        pacing
    }

    #[test]
    fn empty_has_no_summary() {
        assert_eq!(Pacing::default().summary(), None);
    }

    #[test]
    fn steady_frames_give_their_rate() {
        let summary = steady(300, FRAME_60).summary().unwrap();
        assert!((summary.fps - 60.0).abs() < 0.1, "{}", summary.fps);
        assert!((summary.frame_ms - 16.667).abs() < 0.01);
        assert_eq!(summary.spikes, 0);
        assert!((summary.low_1.unwrap() - 60.0).abs() < 0.1);
        assert_eq!(summary.low_01, None);
    }

    #[test]
    fn few_frames_have_no_percentiles() {
        let summary = steady(50, FRAME_60).summary().unwrap();
        assert_eq!(summary.low_1, None);
    }

    #[test]
    fn a_slow_frame_is_a_spike_and_the_low() {
        let mut pacing = steady(200, FRAME_60);
        pacing.push(50_000);
        for _ in 0..30 {
            pacing.push(FRAME_60);
        }
        let summary = pacing.summary().unwrap();
        assert_eq!(summary.spikes, 1);
        assert!((summary.max_ms - 50.0).abs() < 0.01);
        assert!((summary.low_1.unwrap() - 30.0).abs() < 0.5);
        assert!((summary.spike_ms - 25.0).abs() < 0.1);
    }

    #[test]
    fn the_window_forgets_old_frames() {
        let mut pacing = steady(100, 100_000);
        for _ in 0..700 {
            pacing.push(FRAME_60);
        }
        let summary = pacing.summary().unwrap();
        assert!(summary.max_ms < 17.0, "{}", summary.max_ms);
        assert_eq!(summary.spikes, 0);
    }

    #[test]
    fn the_lows_remember_a_minute() {
        let mut pacing = steady(1, 50_000);
        for _ in 0..2000 {
            pacing.push(FRAME_60);
        }
        let summary = pacing.summary().unwrap();
        assert!(summary.max_ms < 17.0, "{}", summary.max_ms);
        assert!((summary.low_01.unwrap() - 30.0).abs() < 0.5);
        for _ in 0..2000 {
            pacing.push(FRAME_60);
        }
        assert!((pacing.summary().unwrap().low_01.unwrap() - 60.0).abs() < 0.1);
        assert!(pacing.total_us <= LOWS_US);
    }

    #[test]
    fn one_frame_longer_than_the_window_stays() {
        let mut pacing = Pacing::default();
        pacing.push(FRAME_60);
        pacing.push(11_000_000);
        let summary = pacing.summary().unwrap();
        assert_eq!((summary.min_ms, summary.max_ms), (11_000.0, 11_000.0));
    }

    #[test]
    fn recent_gives_the_last_frames_after_the_empty_start() {
        let mut pacing = steady(3, FRAME_60);
        pacing.push(40_000);
        let recent = pacing.recent(6);
        assert_eq!(recent.len(), 6);
        assert_eq!(recent[..2], [None, None]);
        assert_eq!(recent[5], Some(40.0));
        assert_eq!(pacing.recent(2).len(), 2);
        assert_eq!(pacing.recent(2)[1], Some(40.0));
    }
}
