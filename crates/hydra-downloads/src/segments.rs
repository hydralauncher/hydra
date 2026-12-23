//! Shares a file's missing bytes out among the connections.
//!
//! Each connection asks for one long range after the other: few requests (some
//! hosters count them) and little time lost between them. Once every byte is
//! handed out, a free connection takes half of the longest range left, so a
//! slow connection never holds up the end of the file.

use std::collections::HashMap;

use crate::range_state::SavedRange;

const LONGEST: u64 = 256 * 1024 * 1024;
/// The longest where writes past the end of the file are slow
const LONGEST_IN_ORDER: u64 = 32 * 1024 * 1024;
/// Less than this is not worth another request.
const SMALLEST_SPLIT: u64 = 2 * 1024 * 1024;
/// Both halves of a split range are worth a request.
const SMALLEST_TO_SPLIT: u64 = 2 * SMALLEST_SPLIT;
/// Ranges are planned for the requests left divided by this; the others are
/// for splits and retries.
const REQUEST_RESERVE_DIVISOR: u64 = 2;
/// Bytes per second while a speed is unknown, so that range counts as the
/// slowest.
const UNKNOWN_SPEED: f64 = 1.0;
/// A new range should last this many seconds, or asking for it costs more
/// than it brings.
const WORTH_ASKING: f64 = 3.0;
const ALIGN: u64 = 64 * 1024;

struct Active {
    next: u64,
    end: u64,
    /// Bytes per second
    speed: Option<f64>,
}

pub struct Segments {
    /// Handed out to nobody, in order
    free: Vec<SavedRange>,
    active: HashMap<usize, Active>,
    shortest: u64,
    longest: u64,
    /// Requests left (some links allow only so many)
    requests: usize,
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
        }
    }

    /// The next range `[start, end)` for `connection`, which reached `speed`
    /// bytes per second in its last one.
    pub fn take(&mut self, connection: usize, speed: Option<f64>) -> Option<SavedRange> {
        if self.requests == 0 {
            return None;
        }
        let range = self.take_free(speed).or_else(|| self.split())?;
        self.requests -= 1;
        self.active.insert(
            connection,
            Active {
                next: range[0],
                end: range[1],
                speed: None,
            },
        );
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
        let [next, end] = range;
        self.active.insert(
            connection,
            Active {
                next,
                end,
                speed: None,
            },
        );
        true
    }

    /// Long while much is left, shorter towards the end.
    fn take_free(&mut self, speed: Option<f64>) -> Option<SavedRange> {
        let left: u64 = self.free.iter().map(|gap| gap[1] - gap[0]).sum();
        let share = left / (self.active.len() as u64 + 1);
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

    /// The second half of the range that takes longest to finish.
    fn split(&mut self) -> Option<SavedRange> {
        let longest = self
            .active
            .values_mut()
            .filter(|a| a.end - a.next >= SMALLEST_TO_SPLIT)
            .max_by(|a, b| seconds_left(a).total_cmp(&seconds_left(b)))?;
        if seconds_left(longest) < WORTH_ASKING {
            return None;
        }
        let half = ((longest.end - longest.next) / 2).next_multiple_of(ALIGN);
        let middle = longest.next + half;
        let range = [middle, longest.end];
        longest.end = middle;
        Some(range)
    }

    /// Whether another connection would find something to do.
    pub fn has_work(&self) -> bool {
        self.requests > 0
            && (!self.free.is_empty()
                || self
                    .active
                    .values()
                    .any(|a| a.end - a.next >= SMALLEST_TO_SPLIT))
    }

    /// `connection` received the next `bytes` of its range. Returns how many of
    /// them it saves: fewer when another connection took the range's end.
    pub fn claim(&mut self, connection: usize, bytes: u64, speed: Option<f64>) -> u64 {
        let Some(active) = self.active.get_mut(&connection) else {
            return 0;
        };
        let mine = bytes.min(active.end - active.next);
        active.next += mine;
        active.speed = speed.or(active.speed);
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

    #[test]
    fn ranges_get_shorter_towards_the_end() {
        let mut s = Segments::new(vec![[0, 1000 * MB]], 8 * MB, true, usize::MAX);
        assert_eq!(s.take(0, None), Some([0, 256 * MB]));
        assert_eq!(s.take(1, None), Some([256 * MB, 512 * MB]));
        let mut requests = 2;
        while let Some([start, end]) = s.take(2, None) {
            s.claim(2, end - start, None);
            s.release(2);
            requests += 1;
            if s.free.is_empty() {
                break;
            }
        }
        assert!(requests < 15, "{requests} requests");
    }

    #[test]
    fn the_end_is_shared() {
        let mut s = Segments::new(vec![[0, 100 * MB]], 100 * MB, true, usize::MAX);
        assert_eq!(s.take(0, None), Some([0, 100 * MB]));
        assert_eq!(s.claim(0, 20 * MB, Some(MB as f64)), 20 * MB);
        assert!(s.has_work());
        assert_eq!(s.take(1, None), Some([60 * MB, 100 * MB]));
        // nothing worth a request is left of either
        assert_eq!(s.claim(0, 38 * MB, None), 38 * MB);
        s.claim(1, 37 * MB, None);
        assert_eq!(s.take(2, None), None);
        assert!(!s.has_work());
        // the rest of its answer belongs to the other connection
        assert_eq!(s.claim(0, 5 * MB, None), 2 * MB);
        assert_eq!(s.left(0), 0);
    }

    #[test]
    fn a_failed_range_goes_to_another_connection() {
        let mut s = Segments::new(
            vec![[0, 10 * MB], [50 * MB, 60 * MB]],
            8 * MB,
            true,
            usize::MAX,
        );
        assert_eq!(s.take(0, None), Some([0, 10 * MB]));
        assert_eq!(s.take(1, None), Some([50 * MB, 60 * MB]));
        s.claim(0, 3 * MB, None);
        s.release(0);
        assert_eq!(s.take(2, None), Some([3 * MB, 10 * MB]));
        s.claim(2, 7 * MB, None);
        s.release(2);
        assert!(s.free.is_empty());
    }

    #[test]
    fn requests_can_run_out() {
        let mut s = Segments::new(vec![[0, 100 * MB]], 8 * MB, true, 2);
        assert!(s.take_exact(0, [0, 8 * MB]));
        assert!(s.take(1, None).is_some());
        assert_eq!(s.take(2, None), None);
        assert!(!s.has_work());
    }
}
