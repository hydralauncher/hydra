//! CSS transitions of things GPUI's style transitions don't cover (a
//! `transform`, a value drawn on the CPU): a 0..1 level per key that eases
//! toward 1 while its state is on, and the hover state of keyed elements.
//!
//! A transition interrupted midway starts again from where it was, over the
//! full duration. A key seen for the first time starts at its target.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use gpui::{Div, Stateful, StatefulInteractiveElement, Window};

struct State {
    on: bool,
    since: Instant,
    from: f32,
    ms: f32,
    easing: fn(f32) -> f32,
}

impl State {
    fn value(&self, now: Instant) -> (f32, bool) {
        let t = (now.duration_since(self.since).as_secs_f32() * 1000. / self.ms.max(1.)).min(1.);
        let to = if self.on { 1. } else { 0. };
        (self.from + (to - self.from) * (self.easing)(t), t < 1.)
    }
}

thread_local! {
    static STATES: RefCell<HashMap<String, State>> = RefCell::new(HashMap::new());
    static HOVERED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// How far toward "on" the transition of `key` is.
pub fn level(key: &str, on: bool, ms: f32, easing: fn(f32) -> f32, window: &mut Window) -> f32 {
    let now = Instant::now();
    STATES.with(|states| {
        let mut states = states.borrow_mut();
        let state = states.entry(key.to_string()).or_insert(State {
            on,
            since: now,
            from: if on { 1. } else { 0. },
            ms,
            easing,
        });
        if state.on != on {
            let (current, _) = state.value(now);
            *state = State {
                on,
                since: now,
                from: current,
                ms,
                easing,
            };
        }
        let (value, running) = state.value(now);
        if running {
            window.request_animation_frame();
        }
        value
    })
}

/// Whether the element tracked by [`track_hover`] under `key` is hovered.
pub fn hovered(key: &str) -> bool {
    HOVERED.with(|h| h.borrow().contains(key))
}

/// Keep [`hovered`] for `key` up to date.
pub fn track_hover(el: Stateful<Div>, key: impl Into<String>) -> Stateful<Div> {
    let key = key.into();
    el.on_hover(move |hovered, window, _| {
        HOVERED.with(|h| {
            let mut h = h.borrow_mut();
            if *hovered {
                h.insert(key.clone());
            } else {
                h.remove(&key);
            }
        });
        window.refresh();
    })
}

thread_local! {
    static BOUNDS: RefCell<HashMap<String, gpui::Bounds<gpui::Pixels>>> =
        RefCell::new(HashMap::new());
    /// The unsnapped boxes of every probe, kept only while a test script
    /// runs (its `bounds <key>` command prints them).
    static EXACT: RefCell<HashMap<String, gpui::Bounds<gpui::Pixels>>> =
        RefCell::new(HashMap::new());
}

static RECORD_EXACT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Keep every probe's unsnapped box too (the test script turns it on).
pub fn record_exact(on: bool) {
    RECORD_EXACT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// A probe's box before snapping, while [`record_exact`] is on.
pub fn exact_bounds(key: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
    EXACT.with(|b| b.borrow().get(key).copied())
}

/// The keys of the probes recorded under [`record_exact`] that start with
/// `prefix`, sorted.
pub fn exact_keys(prefix: &str) -> Vec<String> {
    let mut keys: Vec<String> = EXACT.with(|b| {
        b.borrow()
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect()
    });
    keys.sort();
    keys
}

/// An absolute child that records its parent's padding box under `key`
/// after layout, for the next frame to read; the window redraws when it
/// moved.
pub fn probe(key: impl Into<String>) -> gpui::AnyElement {
    use gpui::{IntoElement, Styled};
    let key = key.into();
    gpui::canvas(
        move |bounds, window, _| {
            if RECORD_EXACT.load(std::sync::atomic::Ordering::Relaxed) {
                let exact = window.unsnapped_prepaint_bounds().unwrap_or(bounds);
                EXACT.with(|b| b.borrow_mut().insert(key.clone(), exact));
            }
            let changed =
                BOUNDS.with(|b| b.borrow_mut().insert(key.clone(), bounds)) != Some(bounds);
            if changed {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// [`probe`] recording the fractional box, before pixel snapping, for a
/// size the page feeds back into its layout (the settings tab row's
/// max-content width).
pub fn probe_exact(key: impl Into<String>) -> gpui::AnyElement {
    use gpui::{IntoElement, Styled};
    let key = key.into();
    gpui::canvas(
        move |bounds, window, _| {
            let bounds = window.unsnapped_prepaint_bounds().unwrap_or(bounds);
            let changed =
                BOUNDS.with(|b| b.borrow_mut().insert(key.clone(), bounds)) != Some(bounds);
            if changed {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// What [`probe`] recorded under `key`.
pub fn bounds(key: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
    BOUNDS.with(|b| b.borrow().get(key).copied())
}
