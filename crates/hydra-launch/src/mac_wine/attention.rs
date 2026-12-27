//! Whether a game that still runs is being played. One that hangs in the
//! background after its window went, or does nothing at all, must not collect
//! playtime for ever.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::desktop;
use super::run_log::counters::usage;

/// Of one processor core. A game that draws needs more, paused or not.
const NEAR_ZERO: f64 = 0.01;
/// How often the windows are looked up.
const LOOK: Duration = Duration::from_secs(20);
/// Without a window: a game that had one, and one that hasn't yet.
const WINDOW_GONE: Duration = Duration::from_secs(3 * 60);
const NO_WINDOW_YET: Duration = Duration::from_secs(15 * 60);
/// With a window that nothing happens in. Somebody may be reading.
const STILL: Duration = Duration::from_secs(15 * 60);

#[derive(Debug)]
struct Game {
    processor: HashMap<u32, u64>,
    looked: Instant,
    had_window: bool,
    last_window: Instant,
    last_busy: Instant,
}

impl Game {
    fn new(now: Instant) -> Game {
        Game {
            processor: HashMap::new(),
            looked: now,
            had_window: false,
            last_window: now,
            last_busy: now,
        }
    }

    fn is_played(&self, now: Instant) -> bool {
        let without = if self.had_window {
            WINDOW_GONE
        } else {
            NO_WINDOW_YET
        };
        now.duration_since(self.last_window) < without && now.duration_since(self.last_busy) < STILL
    }

    /// `busy`: cores in use; `window`: whether there is one, None when that
    /// isn't known.
    fn look(&mut self, now: Instant, busy: f64, window: Option<bool>) {
        if busy >= NEAR_ZERO {
            self.last_busy = now;
        }
        match window {
            Some(true) => {
                self.had_window = true;
                self.last_window = now;
            }
            Some(false) => {}
            None => self.last_window = now,
        }
    }
}

/// The games that run, by their keys.
#[derive(Debug, Default)]
pub struct Attention {
    games: HashMap<String, Game>,
}

impl Attention {
    /// Looks at the game's processes. False once nobody can be playing it.
    pub fn is_played(&mut self, key: &str, pids: &[u32]) -> bool {
        let now = Instant::now();
        let known = self.games.contains_key(key);
        let game = self
            .games
            .entry(key.to_string())
            .or_insert_with(|| Game::new(now));
        if known && now.duration_since(game.looked) < LOOK {
            return game.is_played(now);
        }
        let passed = now.duration_since(game.looked).as_nanos().max(1) as f64;
        game.looked = now;
        let used: HashMap<u32, u64> = pids
            .iter()
            .filter_map(|pid| Some((*pid, usage(*pid)?.cpu_ns)))
            .collect();
        let spent: u64 = used
            .iter()
            .map(|(pid, time)| {
                let before = game.processor.get(pid).copied().unwrap_or(0);
                time.saturating_sub(before)
            })
            .sum();
        game.processor = used;
        let window = desktop::with_windows().map(|all| pids.iter().any(|pid| all.contains(pid)));
        let was = game.is_played(now);
        game.look(now, spent as f64 / passed, window);
        let is = game.is_played(now);
        if was && !is {
            log::info!("[mac_wine] {key} runs, but nobody can be playing it: no more playtime");
        }
        is
    }

    pub fn ended(&mut self, key: &str) {
        self.games.remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    /// How long the game counts when each look finds the same.
    fn minutes(busy: f64, window: Option<bool>, had_window: bool) -> u32 {
        let start = Instant::now();
        let mut game = Game::new(start);
        if had_window {
            game.look(start, 1.0, Some(true));
        }
        (1..=600)
            .find(|minute| {
                let now = start + MINUTE * *minute;
                game.look(now, busy, window);
                !game.is_played(now)
            })
            .unwrap_or(600)
    }

    #[test]
    fn a_game_that_runs_counts() {
        assert_eq!(minutes(0.8, Some(true), true), 600);
        // paused, in the background or minimized
        assert_eq!(minutes(0.02, Some(true), true), 600);
        // macOS doesn't tell about windows
        assert_eq!(minutes(0.8, None, false), 600);
    }

    #[test]
    fn a_game_that_hangs_stops_counting() {
        assert_eq!(minutes(1.0, Some(false), true), 3);
        assert_eq!(minutes(0.0, Some(false), true), 3);
        assert_eq!(minutes(0.0, Some(true), true), 15);
        assert_eq!(minutes(0.5, Some(false), false), 15);
    }

    #[test]
    fn a_game_that_comes_back_counts_again() {
        let start = Instant::now();
        let mut game = Game::new(start);
        game.look(start, 1.0, Some(true));
        let later = start + MINUTE * 60;
        game.look(later, 0.0, Some(false));
        assert!(!game.is_played(later));
        game.look(later, 0.5, Some(true));
        assert!(game.is_played(later));
    }
}
