//! The counts behind `ui_summary`.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value, json};

use crate::Click;
use crate::clock::{HOUR, MINUTE};

/// A summary is made after this long.
const PERIOD: u64 = 8 * HOUR;
/// Without a screen change or click for this long, nobody is looking (the
/// tray, a game, a sleeping PC): the rest isn't counted as time on screen.
const IDLE: u64 = 10 * MINUTE;
const MAX_CLICKS: usize = 300;
/// Of each map that says more about the clicks. One that doesn't fit is
/// dropped: the click itself is counted.
const MAX_PARTS: usize = 300;
const MS_PER_SECOND: u64 = 1000;

/// The screen, the button and which part of it.
type Part = (&'static str, &'static str, &'static str);

#[derive(Default)]
pub struct Counters {
    screens: BTreeMap<&'static str, u32>,
    screen_ms: BTreeMap<&'static str, u64>,
    clicks: HashMap<(&'static str, &'static str), u32>,
    /// Which of the elements that share a button's name were clicked.
    details: HashMap<Part, u32>,
    /// Where on the large buttons the pointer was.
    areas: HashMap<Part, u32>,
    /// The search fields that were typed in, by screen.
    typed: BTreeMap<(&'static str, &'static str), u32>,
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
        self.screens.is_empty() && self.clicks.is_empty() && self.typed.is_empty()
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

    pub fn click(&mut self, click: Click, now: u64) {
        self.last = now;
        let screen = self.current();
        let mut key = (screen, click.button);
        if self.clicks.len() >= MAX_CLICKS && !self.clicks.contains_key(&key) {
            key = ("other", "other");
        }
        let count = self.clicks.entry(key).or_default();
        *count = count.saturating_add(1);
        let count = &mut self.input[click.input as usize];
        *count = count.saturating_add(1);
        if let Some(detail) = click.detail {
            self.detail(click.button, detail);
        }
        if let Some(area) = click.area {
            add_part(&mut self.areas, (screen, click.button, area));
        }
    }

    /// More about a click that was just counted.
    pub fn detail(&mut self, button: &'static str, detail: &'static str) {
        let part = (self.current(), button, detail);
        add_part(&mut self.details, part);
    }

    pub fn typed(&mut self, field: &'static str, now: u64) {
        self.last = now;
        let count = self.typed.entry((self.current(), field)).or_default();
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
        let typed: BTreeMap<String, u32> = self
            .typed
            .iter()
            .map(|((screen, field), count)| (format!("{screen}:{field}"), *count))
            .collect();
        let [mouse, keyboard, controller] = self.input;
        let properties = json!({
            "screens": self.screens,
            "screen_seconds": seconds,
            "clicks": clicks,
            "click_details": parts(&self.details),
            "click_areas": parts(&self.areas),
            "typed": typed,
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

fn add_part(parts: &mut HashMap<Part, u32>, part: Part) {
    if parts.len() >= MAX_PARTS && !parts.contains_key(&part) {
        return;
    }
    let count = parts.entry(part).or_default();
    *count = count.saturating_add(1);
}

/// `{"screen:button:part": count}`.
fn parts(parts: &HashMap<Part, u32>) -> BTreeMap<String, u32> {
    parts
        .iter()
        .map(|((screen, button, part), count)| (format!("{screen}:{button}:{part}"), *count))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Input;

    fn click(button: &'static str) -> Click {
        Click::new(button, Input::Mouse)
    }

    #[test]
    fn a_click_keeps_its_name_and_says_more_beside_it() {
        let mut counters = Counters::default();
        counters.screen("home", 0);
        counters.click(click("home_tab").detail(Some("weekly")), 1);
        counters.click(click("home_tab").detail(Some("hot")), 2);
        counters.click(click("game_card").area(Some("top_left")), 3);
        counters.detail("game_card", "4");
        let properties = counters.properties();
        assert_eq!(
            properties["clicks"],
            json!({ "home:home_tab": 2, "home:game_card": 1 })
        );
        assert_eq!(
            properties["click_details"],
            json!({
                "home:home_tab:weekly": 1,
                "home:home_tab:hot": 1,
                "home:game_card:4": 1,
            })
        );
        assert_eq!(
            properties["click_areas"],
            json!({ "home:game_card:top_left": 1 })
        );
        assert_eq!(properties["input"]["mouse"], 3);
    }

    #[test]
    fn typing_is_no_click() {
        let mut counters = Counters::default();
        counters.screen("catalogue", 0);
        counters.typed("filter_genres", 1);
        let properties = counters.properties();
        assert_eq!(properties["typed"], json!({ "catalogue:filter_genres": 1 }));
        assert_eq!(properties["clicks"], json!({}));
        assert_eq!(properties["input"]["keyboard"], 0);
    }

    #[test]
    fn a_new_summary_starts_empty_on_the_same_screen() {
        let mut counters = Counters::default();
        counters.screen("home", 0);
        counters.click(click("game_card").detail(Some("1")).area(Some("center")), 1);
        counters.typed("search", 2);
        counters.reset();
        assert!(counters.is_empty());
        let properties = counters.properties();
        for map in ["clicks", "click_details", "click_areas", "typed"] {
            assert_eq!(properties[map], json!({}), "{map}");
        }
        assert_eq!(counters.current(), "home");
    }

    #[test]
    fn what_does_not_fit_is_dropped_but_the_click_counts() {
        let mut parts = HashMap::new();
        for index in 0..MAX_PARTS {
            let name: &'static str = Box::leak(index.to_string().into_boxed_str());
            add_part(&mut parts, ("home", "game_card", name));
        }
        add_part(&mut parts, ("home", "game_card", "one_more"));
        add_part(&mut parts, ("home", "game_card", "7"));
        assert_eq!(parts.len(), MAX_PARTS);
        assert_eq!(parts[&("home", "game_card", "7")], 2);
    }
}
