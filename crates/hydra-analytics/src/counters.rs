//! The counts behind `ui_summary`.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value, json};

use crate::clock::{HOUR, MINUTE};
use crate::event::Input;

/// A summary is made after this long.
const PERIOD: u64 = 8 * HOUR;
/// Without a screen change or click for this long, nobody is looking (the
/// tray, a game, a sleeping PC): the rest isn't counted as time on screen.
const IDLE: u64 = 10 * MINUTE;
const MAX_CLICKS: usize = 300;
const MS_PER_SECOND: u64 = 1000;

#[derive(Default)]
pub struct Counters {
    screens: BTreeMap<&'static str, u32>,
    screen_ms: BTreeMap<&'static str, u64>,
    clicks: HashMap<(&'static str, &'static str), u32>,
    /// mouse, keyboard, controller
    input: [u32; 3],
    /// The first and the last counted action (`clock::up_ms`).
    started: Option<u64>,
    last: u64,
    active_ms: u64,
    /// The screen on show; it outlives a summary.
    screen: Option<&'static str>,
}

impl Counters {
    pub fn is_empty(&self) -> bool {
        self.screens.is_empty() && self.clicks.is_empty()
    }

    /// When the last counted action was.
    pub fn last(&self) -> u64 {
        self.last
    }

    /// Counts the time up to `now`, or up to the idle limit. None without a
    /// screen on show.
    pub fn touch(&mut self, now: u64) {
        if self.started.is_none() {
            self.started = Some(now);
            self.last = now;
            return;
        }
        let Some(screen) = self.screen else { return };
        let gap = now.saturating_sub(self.last).min(IDLE);
        self.active_ms += gap;
        *self.screen_ms.entry(screen).or_default() += gap;
        self.last += gap;
    }

    /// Enough was counted for a summary.
    pub fn is_due(&self, now: u64) -> bool {
        self.started
            .is_some_and(|started| now.saturating_sub(started) >= PERIOD)
    }

    pub fn screen(&mut self, name: &'static str, now: u64) {
        self.screen_again(name, now);
        let views = self.screens.entry(name).or_default();
        *views = views.saturating_add(1);
    }

    pub fn screen_again(&mut self, name: &'static str, now: u64) {
        self.screen = Some(name);
        self.last = now;
    }

    pub fn no_screen(&mut self) {
        self.screen = None;
    }

    pub fn click(&mut self, button: &'static str, input: Input, now: u64) {
        self.last = now;
        let mut key = (self.current(), button);
        if self.clicks.len() >= MAX_CLICKS && !self.clicks.contains_key(&key) {
            key = ("other", "other");
        }
        let count = self.clicks.entry(key).or_default();
        *count = count.saturating_add(1);
        let count = &mut self.input[input as usize];
        *count = count.saturating_add(1);
    }

    pub fn current(&self) -> &'static str {
        self.screen.unwrap_or("other")
    }

    /// `ui_summary`'s properties.
    pub fn properties(&self) -> Map<String, Value> {
        let seconds: Map<String, Value> = self
            .screen_ms
            .iter()
            .map(|(name, ms)| {
                (
                    name.to_string(),
                    json!((ms + MS_PER_SECOND / 2) / MS_PER_SECOND),
                )
            })
            .collect();
        let clicks: BTreeMap<String, u32> = self
            .clicks
            .iter()
            .map(|((screen, button), count)| (format!("{screen}:{button}"), *count))
            .collect();
        let [mouse, keyboard, controller] = self.input;
        let properties = json!({
            "screens": self.screens,
            "screen_seconds": seconds,
            "clicks": clicks,
            "input": { "mouse": mouse, "keyboard": keyboard, "controller": controller },
            "duration_s": self.active_ms / MS_PER_SECOND,
        });
        properties.as_object().cloned().unwrap_or_default()
    }

    /// Starts over on the same screen.
    pub fn reset(&mut self) {
        *self = Counters {
            screen: self.screen,
            ..Counters::default()
        };
    }
}
