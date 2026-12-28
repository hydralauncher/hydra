use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const HISTORY: usize = 15;
const PAUSE_MS: f64 = 50.0;
const PULL: f64 = 0.08;
const MIN_SAMPLES: usize = 5;
const SAMPLE_TOLERANCE: f64 = 0.25;
const MAX_DRIFT_PERIODS: f64 = 1.5;
const MIN_GAP_MS: f64 = 1.0;

#[derive(Default)]
struct Clock {
    last: Option<(Instant, Instant)>,
    gaps: VecDeque<f64>,
}

fn millis(ms: f64) -> Duration {
    Duration::from_secs_f64(ms.max(0.0) / 1000.0)
}

impl Clock {
    fn period(&self) -> Option<f64> {
        if self.gaps.len() < MIN_SAMPLES {
            return None;
        }
        let mut sorted: Vec<f64> = self.gaps.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let near = || {
            sorted
                .iter()
                .filter(|gap| (**gap - median).abs() < median * SAMPLE_TOLERANCE)
        };
        Some(near().sum::<f64>() / near().count() as f64)
    }

    fn frame(&mut self, now: Instant) -> Instant {
        let Some((last, shown)) = self.last else {
            self.last = Some((now, now));
            return now;
        };
        let gap = now.duration_since(last).as_secs_f64() * 1000.0;
        if gap > PAUSE_MS {
            self.last = Some((now, now));
            return now;
        }
        let next = match self.period() {
            Some(period) => {
                let expected = shown + millis((gap / period).round() * period);
                let late = now.saturating_duration_since(expected).as_secs_f64() * 1000.0;
                let early = expected.saturating_duration_since(now).as_secs_f64() * 1000.0;
                if late.max(early) > period * MAX_DRIFT_PERIODS {
                    now.max(shown)
                } else {
                    (expected + millis(late * PULL) - millis(early * PULL)).max(shown)
                }
            }
            None => now.max(shown),
        };
        if gap > MIN_GAP_MS {
            if self.gaps.len() == HISTORY {
                self.gaps.pop_front();
            }
            self.gaps.push_back(gap);
        }
        self.last = Some((now, next));
        next
    }
}

thread_local! {
    static CLOCK: RefCell<Clock> = RefCell::new(Clock::default());
}

pub fn frame() -> Instant {
    CLOCK.with(|clock| clock.borrow_mut().frame(Instant::now()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(gaps: &[f64]) -> Vec<f64> {
        let mut clock = Clock::default();
        let mut now = Instant::now();
        let mut shown = clock.frame(now);
        gaps.iter()
            .map(|gap| {
                now += millis(*gap);
                let next = clock.frame(now);
                let step = next.duration_since(shown).as_secs_f64() * 1000.0;
                shown = next;
                step
            })
            .collect()
    }

    #[test]
    fn uneven_starts_become_even_steps() {
        let mut gaps = vec![6.94; 20];
        gaps.extend([7.5, 6.4, 10.1, 3.8, 6.9, 7.4, 6.5]);
        for step in &steps(&gaps)[20..] {
            assert!((step - 6.94).abs() < 0.4, "{step}");
        }
    }

    #[test]
    fn a_skipped_refresh_moves_two_steps() {
        let mut gaps = vec![6.94; 20];
        gaps.push(13.9);
        let step = steps(&gaps)[20];
        assert!((step - 13.88).abs() < 0.2, "{step}");
    }

    #[test]
    fn it_never_drifts_from_the_real_time() {
        let mut clock = Clock::default();
        let mut now = Instant::now();
        for i in 0..2000 {
            now += millis(if i % 3 == 0 { 7.3 } else { 6.8 });
            let shown = clock.frame(now);
            let apart = now
                .saturating_duration_since(shown)
                .max(shown.saturating_duration_since(now));
            assert!(apart < millis(3.0));
        }
    }

    #[test]
    fn a_pause_starts_over() {
        let mut clock = Clock::default();
        let start = Instant::now();
        clock.frame(start);
        let later = start + millis(500.0);
        assert_eq!(clock.frame(later), later);
    }
}
