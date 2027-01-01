//! Shares a file's missing bytes out among the connections.
//!
//! Each connection asks for one long range after the other: few requests (some
//! hosters count them) and little time lost between them. Once every byte is
//! handed out, a free connection takes half of the longest range left, or what
//! a silent or much slower connection would still receive, so that none holds
//! up the end of the file.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::range_state::SavedRange;

const LONGEST: u64 = 256 * 1024 * 1024;
/// The longest where writes past the end of the file are slow
const LONGEST_IN_ORDER: u64 = 32 * 1024 * 1024;
/// Less than this is not worth another request.
const SMALLEST_SPLIT: u64 = 2 * 1024 * 1024;
/// Both halves of a split range are worth a request.
const SMALLEST_TO_SPLIT: u64 = 2 * SMALLEST_SPLIT;
/// A range is at most the bytes left divided by this, so that connections that
/// start later find work too.
const SHARES: u64 = 8;
/// Ranges are planned for the requests left divided by this; the others are
/// for splits and retries.
const REQUEST_RESERVE_DIVISOR: u64 = 2;
/// Bytes per second while a speed is unknown, so that range counts as the
/// slowest.
const UNKNOWN_SPEED: f64 = 1.0;
/// A new range should last this many seconds, or asking for it costs more
/// than it brings.
const WORTH_ASKING: f64 = 3.0;
/// A range that ends sooner than in this many seconds is not split.
const WORTH_SPLITTING: f64 = 0.75;
/// A connection that stopped receiving is silent after this.
const SILENT: Duration = Duration::from_secs(2);
/// A connection is slow when another one is this many times faster.
const MUCH_FASTER: f64 = 4.0;
/// Less of a slow connection's range is not worth another request.
const SMALLEST_TAKEOVER: u64 = 256 * 1024;
const ALIGN: u64 = 64 * 1024;

struct Active {
    next: u64,
    end: u64,
    /// Bytes per second
    speed: Option<f64>,
    /// When it last received bytes of this range (None: no answer yet)
    heard: Option<Instant>,
}

impl Active {
    fn new([next, end]: SavedRange) -> Self {
        Active {
            next,
            end,
            speed: None,
            heard: None,
        }
    }

    fn is_silent(&self, now: Instant) -> bool {
        self.heard
            .is_some_and(|at| now.saturating_duration_since(at) > SILENT)
    }

    /// The bytes at the end of its range that another connection would receive
    /// sooner, when the fastest one gets `fastest` bytes per second.
    fn excess(&self, fastest: f64, now: Instant) -> u64 {
        let left = self.end - self.next;
        if self.is_silent(now) {
            return left;
        }
        let Some(speed) = self.speed.filter(|speed| speed * MUCH_FASTER < fastest) else {
            return 0;
        };
        // it receives this while the new request is on its way
        let lead = (speed as u64).next_multiple_of(ALIGN);
        let excess = left.saturating_sub(lead);
        if excess < SMALLEST_TAKEOVER {
            0
        } else {
            excess
        }
    }
}

pub struct Segments {
    /// Handed out to nobody, in order
    free: Vec<SavedRange>,
    active: HashMap<usize, Active>,
    shortest: u64,
    longest: u64,
    /// Requests left (some links allow only so many)
    requests: usize,
    /// The user's speed limit holds the connections back: none counts as slow
    limited: bool,
}

impl Segments {
    /// `missing` in ranges of at least `shortest` bytes and at most `requests`
    /// of them. `any_order`: writing far past the end of the file is cheap.
    pub fn new(missing: Vec<SavedRange>, shortest: u64, any_order: bool, requests: usize) -> Self {
        Segments {
            free: missing,
            active: HashMap::new(),
            shortest,
            longest: if any_order { LONGEST } else { LONGEST_IN_ORDER },
            requests,
            limited: false,
        }
    }

    pub fn set_limited(&mut self, limited: bool) {
        self.limited = limited;
    }

    /// The next range `[start, end)` for `connection`, which reached `speed`
    /// bytes per second in its last one.
    pub fn take(
        &mut self,
        connection: usize,
        speed: Option<f64>,
        now: Instant,
    ) -> Option<SavedRange> {
        if self.requests == 0 {
            return None;
        }
        let range = self
            .take_free(speed)
            .or_else(|| self.take_over(speed, now))
            .or_else(|| self.split())?;
        self.requests -= 1;
        self.active.insert(connection, Active::new(range));
        Some(range)
    }

    /// Exactly `range`, which was already requested.
    pub fn take_exact(&mut self, connection: usize, range: SavedRange) -> bool {
        let Some(gap) = self
            .free
            .iter()
            .position(|gap| gap[0] == range[0] && range[1] <= gap[1])
        else {
            return false;
        };
        self.free[gap][0] = range[1];
        self.free.retain(|gap| gap[0] < gap[1]);
        self.requests = self.requests.saturating_sub(1);
        self.active.insert(connection, Active::new(range));
        true
    }

    /// Long while much is left, shorter towards the end.
    fn take_free(&mut self, speed: Option<f64>) -> Option<SavedRange> {
        let left: u64 = self.free.iter().map(|gap| gap[1] - gap[0]).sum();
        let share = left / (self.active.len() as u64 + 1).max(SHARES);
        // or the requests run out before the file is complete
        let budget = left / (self.requests as u64 / REQUEST_RESERVE_DIVISOR).max(1);
        let worth_asking = (speed.unwrap_or_default() * WORTH_ASKING) as u64;
        let length = share
            .max(worth_asking)
            .min(self.longest)
            .max(self.shortest)
            .max(budget)
            .next_multiple_of(ALIGN);
        let gap = self.free.first_mut()?;
        let start = gap[0];
        // no tiny range at the end
        let length = if gap[1] - start <= length.saturating_add(SMALLEST_SPLIT) {
            gap[1] - start
        } else {
            length
        };
        gap[0] += length;
        if gap[0] == gap[1] {
            self.free.remove(0);
        }
        Some([start, start + length])
    }

    /// The speed of the fastest connection that is not silent.
    fn fastest(&self, now: Instant) -> f64 {
        self.active
            .values()
            .filter(|a| !a.is_silent(now))
            .filter_map(|a| a.speed)
            .fold(0.0, f64::max)
    }

    /// What a silent or slow connection would still receive.
    fn take_over(&mut self, speed: Option<f64>, now: Instant) -> Option<SavedRange> {
        if self.limited {
            return None;
        }
        let fastest = self.fastest(now).max(speed.unwrap_or_default());
        let slowest = self
            .active
            .values_mut()
            .filter(|a| a.excess(fastest, now) > 0)
            .max_by(|a, b| seconds_left(a).total_cmp(&seconds_left(b)))?;
        let middle = slowest.end - slowest.excess(fastest, now);
        let range = [middle, slowest.end];
        slowest.end = middle;
        log::info!(
            "[JsHttpDownloader] Took {} bytes over from a slow connection",
            range[1] - range[0]
        );
        Some(range)
    }

    /// Whether `connection` is slow and there are requests to spare for asking
    /// for its range again.
    pub fn is_slow(&self, connection: usize, now: Instant) -> bool {
        !self.limited
            && self.requests > REQUEST_RESERVE_DIVISOR as usize * self.active.len()
            && self
                .active
                .get(&connection)
                .is_some_and(|a| a.excess(self.fastest(now), now) > 0)
    }

    /// The second half of the range that takes longest to finish.
    fn split(&mut self) -> Option<SavedRange> {
        let longest = self
            .active
            .values_mut()
            .filter(|a| a.end - a.next >= SMALLEST_TO_SPLIT)
            .max_by(|a, b| seconds_left(a).total_cmp(&seconds_left(b)))?;
        if seconds_left(longest) < WORTH_SPLITTING {
            return None;
        }
        let half = ((longest.end - longest.next) / 2).next_multiple_of(ALIGN);
        let middle = longest.next + half;
        let range = [middle, longest.end];
        longest.end = middle;
        Some(range)
    }

    /// Whether another connection would find something to do.
    pub fn has_work(&self, now: Instant) -> bool {
        let fastest = self.fastest(now);
        self.requests > 0
            && (!self.free.is_empty()
                || self.active.values().any(|a| {
                    a.end - a.next >= SMALLEST_TO_SPLIT
                        || (!self.limited && a.excess(fastest, now) > 0)
                }))
    }

    /// `connection` received the next `bytes` of its range. Returns how many of
    /// them it saves: fewer when another connection took the range's end.
    pub fn claim(
        &mut self,
        connection: usize,
        bytes: u64,
        speed: Option<f64>,
        now: Instant,
    ) -> u64 {
        let Some(active) = self.active.get_mut(&connection) else {
            return 0;
        };
        let mine = bytes.min(active.end - active.next);
        active.next += mine;
        active.speed = speed.or(active.speed);
        active.heard = Some(now);
        mine
    }

    /// The bytes left of `connection`'s range.
    pub fn left(&self, connection: usize) -> u64 {
        self.active.get(&connection).map_or(0, |a| a.end - a.next)
    }

    /// `connection` is done with its range; the rest of it is free again.
    pub fn release(&mut self, connection: usize) {
        if let Some(active) = self.active.remove(&connection)
            && active.next < active.end
        {
            let at = self.free.partition_point(|gap| gap[0] < active.next);
            self.free.insert(at, [active.next, active.end]);
        }
    }
}

fn seconds_left(active: &Active) -> f64 {
    let speed = active.speed.unwrap_or(UNKNOWN_SPEED).max(UNKNOWN_SPEED);
    (active.end - active.next) as f64 / speed
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;
    const LONG_SILENT: Duration = SILENT.saturating_add(Duration::from_secs(1));

    #[test]
    fn ranges_get_shorter_towards_the_end() {
        /// Few for a file of 1000 MB: some hosters count them.
        const MOST_REQUESTS: usize = 40;
        let now = Instant::now();
        let mut s = Segments::new(vec![[0, 1000 * MB]], 8 * MB, true, usize::MAX);
        assert_eq!(s.take(0, None, now), Some([0, 125 * MB]));
        assert_eq!(
            s.take(1, None, now),
            Some([125 * MB, 125 * MB + 7 * MB * 1000 / 64])
        );
        let mut requests = 2;
        while let Some([start, end]) = s.take(2, None, now) {
            s.claim(2, end - start, None, now);
            s.release(2);
            requests += 1;
            if s.free.is_empty() {
                break;
            }
        }
        assert!(requests < MOST_REQUESTS, "{requests} requests");
    }

    #[test]
    fn the_end_is_shared() {
        let now = Instant::now();
        let mut s = Segments::new(vec![[0, 100 * MB]], 100 * MB, true, usize::MAX);
        assert_eq!(s.take(0, None, now), Some([0, 100 * MB]));
        assert_eq!(s.claim(0, 20 * MB, Some(MB as f64), now), 20 * MB);
        assert!(s.has_work(now));
        assert_eq!(s.take(1, None, now), Some([60 * MB, 100 * MB]));
        // nothing worth a request is left of either
        assert_eq!(s.claim(0, 38 * MB, None, now), 38 * MB);
        s.claim(1, 37 * MB, None, now);
        assert_eq!(s.take(2, None, now), None);
        assert!(!s.has_work(now));
        // the rest of its answer belongs to the other connection
        assert_eq!(s.claim(0, 5 * MB, None, now), 2 * MB);
        assert_eq!(s.left(0), 0);
    }

    #[test]
    fn a_failed_range_goes_to_another_connection() {
        let now = Instant::now();
        let mut s = Segments::new(
            vec![[0, 10 * MB], [50 * MB, 60 * MB]],
            8 * MB,
            true,
            usize::MAX,
        );
        assert_eq!(s.take(0, None, now), Some([0, 10 * MB]));
        assert_eq!(s.take(1, None, now), Some([50 * MB, 60 * MB]));
        s.claim(0, 3 * MB, None, now);
        s.release(0);
        assert_eq!(s.take(2, None, now), Some([3 * MB, 10 * MB]));
        s.claim(2, 7 * MB, None, now);
        s.release(2);
        assert!(s.free.is_empty());
    }

    #[test]
    fn requests_can_run_out() {
        let now = Instant::now();
        let mut s = Segments::new(vec![[0, 100 * MB]], 8 * MB, true, 2);
        assert!(s.take_exact(0, [0, 8 * MB]));
        assert!(s.take(1, None, now).is_some());
        assert_eq!(s.take(2, None, now), None);
        assert!(!s.has_work(now));
    }

    /// Two connections with 10 MB each; the first got 2 MB at `speed`.
    fn two(speed: u64, now: Instant) -> Segments {
        let mut s = Segments::new(
            vec![[0, 10 * MB], [50 * MB, 60 * MB]],
            10 * MB,
            true,
            usize::MAX,
        );
        assert_eq!(s.take(0, None, now), Some([0, 10 * MB]));
        assert_eq!(s.take(1, None, now), Some([50 * MB, 60 * MB]));
        s.claim(0, 2 * MB, Some(speed as f64), now);
        s.claim(1, 9 * MB, Some(10.0 * MB as f64), now);
        s
    }

    #[test]
    fn a_slow_connection_keeps_a_second_of_work() {
        let now = Instant::now();
        let mut s = two(MB, now);
        assert!(s.is_slow(0, now));
        assert!(!s.is_slow(1, now));
        assert_eq!(s.take(2, None, now), Some([3 * MB, 10 * MB]));
        assert_eq!(s.left(0), MB);
        // nothing more of it is worth another request
        assert!(!s.is_slow(0, now));
        s.take(3, None, now);
        assert_eq!(s.left(0), MB);
    }

    #[test]
    fn a_silent_connection_loses_its_range() {
        let now = Instant::now();
        let mut s = two(10 * MB, now);
        assert!(!s.is_slow(0, now));
        let later = now + LONG_SILENT;
        s.claim(1, 64 * 1024, Some(10.0 * MB as f64), later);
        assert!(s.has_work(later));
        assert_eq!(s.take(2, None, later), Some([2 * MB, 10 * MB]));
        assert_eq!(s.left(0), 0);
        // what it still receives belongs to the other connection
        assert_eq!(s.claim(0, MB, None, later), 0);
        // one that waits for its answer is not silent
        let later = later + LONG_SILENT;
        assert!(s.is_slow(1, later));
        assert!(!s.is_slow(2, later));
    }

    #[test]
    fn no_connection_is_slow_under_a_speed_limit() {
        let now = Instant::now();
        let mut s = two(MB, now);
        s.set_limited(true);
        assert!(!s.is_slow(0, now));
        // split in halves as usual
        assert_eq!(s.take(2, None, now), Some([6 * MB, 10 * MB]));
    }
}
