//! For a program that runs once per request: the Decky plugin's backend.
//!
//! Each of its runs only collects ([`collect`], [`collected`]) and hands its
//! events to the program that starts it, the plugin's `hydra_plugin.py`, which
//! also holds what the player did in the panel. Every few minutes
//! `hydra_plugin.py` gives all of it to one more run, and that run sends it
//! ([`deliver`]).
//!
//! Screens, clicks and toasts are added up in `kept.json` and go as one
//! `ui_summary` an hour after the first of them; the share with detail sends
//! each screen and click too. While the remote settings can't be read (a Deck
//! away from Wi-Fi), the events wait in the same file.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::clock::{self, HOUR, MINUTE};
use crate::disk::Files;
use crate::engine::{self, COMMAND_FAILED, Draft, EXCEPTION, SUMMARY};
use crate::event::{self, Event};
use crate::{Options, code::ErrorCode};

/// The events a run may hand on. Another name is dropped.
const EVENTS: &[&str] = &[
    "cloud_save",
    COMMAND_FAILED,
    "game_added",
    "game_session",
    "save_location",
    "$screen",
    "ui_click",
    SUMMARY,
    EXCEPTION,
];

/// A summary is made this long after its first action.
const PERIOD: u64 = HOUR;
/// When to try again after a request failed.
const RETRY: u64 = 30 * MINUTE;
/// Events kept while the settings can't be read, the newest.
const MAX_WAITING: usize = 200;
/// Different names counted in one map of a summary.
const MAX_NAMES: usize = 300;
/// A screen on show longer than this was left open, not looked at.
const MAX_SECONDS: u64 = 60 * 60;
const MS_PER_SECOND: u64 = 1000;

/// An event between two runs.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Collected {
    event: String,
    /// When it happened (ms since 1970).
    at: i64,
    #[serde(default)]
    minor: bool,
    properties: Map<String, Value>,
}

/// What the player did in the panel, told by its frontend. The names are
/// checked here: the frontend's come from closed lists too
/// (`decky/src/usage.ts`).
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    /// A screen came on show.
    Screen {
        name: String,
    },
    /// It went, after this long.
    Left {
        name: String,
        seconds: u64,
    },
    Click {
        screen: String,
        button: String,
    },
    /// A toast was shown.
    Toast {
        name: String,
    },
}

#[derive(Debug, Deserialize)]
struct Panel {
    at: i64,
    #[serde(flatten)]
    action: Action,
}

/// One entry of what `hydra_plugin.py` hands over, and whose it is: the user
/// who was signed in when it happened, if `hydra_plugin.py` knew of one.
#[derive(Debug, Deserialize)]
struct Held {
    #[serde(default)]
    user: Option<String>,
    #[serde(flatten)]
    entry: Entry,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Entry {
    /// From [`collected`].
    Collected(Collected),
    Panel(Panel),
}

/// The counts behind the next `ui_summary`.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Tally {
    /// The first and the last action (ms since 1970).
    started: i64,
    last: i64,
    screens: BTreeMap<String, u32>,
    screen_seconds: BTreeMap<String, u64>,
    clicks: BTreeMap<String, u32>,
    toasts: BTreeMap<String, u32>,
}

/// `kept.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// Whose it is, once someone signed in.
    user: Option<String>,
    tally: Tally,
    waiting: Vec<Collected>,
}

fn checked(name: &str) -> &str {
    if event::is_name(name) { name } else { "other" }
}

fn add<N: Copy + Default + std::ops::AddAssign>(map: &mut BTreeMap<String, N>, key: String, n: N) {
    let key = if map.len() >= MAX_NAMES && !map.contains_key(&key) {
        "other".into()
    } else {
        key
    };
    *map.entry(key).or_default() += n;
}

impl Tally {
    fn is_empty(&self) -> bool {
        self.started == 0
    }

    fn note(&mut self, at: i64) {
        if self.is_empty() {
            self.started = at.max(1);
        }
        self.last = self.last.max(at);
    }

    fn count(&mut self, action: &Action, at: i64) {
        self.note(at);
        match action {
            Action::Screen { name } => add(&mut self.screens, checked(name).into(), 1),
            Action::Left { name, seconds } => add(
                &mut self.screen_seconds,
                checked(name).into(),
                (*seconds).min(MAX_SECONDS),
            ),
            Action::Click { screen, button } => add(
                &mut self.clicks,
                format!("{}:{}", checked(screen), checked(button)),
                1,
            ),
            Action::Toast { name } => add(&mut self.toasts, checked(name).into(), 1),
        }
    }

    /// How long until the summary, in ms. A clock that moved back doesn't put
    /// it off for longer than a period.
    fn due_in(&self, now: i64) -> u64 {
        let passed = now.saturating_sub(self.started);
        u64::try_from(passed).map_or(0, |passed| PERIOD.saturating_sub(passed))
    }

    fn summary(&self) -> Collected {
        let properties = json!({
            "screens": self.screens,
            "screen_seconds": self.screen_seconds,
            "clicks": self.clicks,
            "toasts": self.toasts,
            "duration_s": self.screen_seconds.values().sum::<u64>(),
        });
        Collected {
            event: SUMMARY.into(),
            at: self.last,
            minor: false,
            properties: properties.as_object().cloned().unwrap_or_default(),
        }
    }
}

/// The action as an event of its own, for the share with detail.
fn detail(action: &Action, at: i64) -> Option<Collected> {
    let (event, properties) = match action {
        Action::Screen { name } => ("$screen", json!({ "$screen_name": checked(name) })),
        Action::Click { screen, button } => (
            "ui_click",
            json!({ "screen": checked(screen), "button": checked(button) }),
        ),
        Action::Left { .. } | Action::Toast { .. } => return None,
    };
    Some(Collected {
        event: event.into(),
        at,
        minor: true,
        properties: properties.as_object().cloned().unwrap_or_default(),
    })
}

/// Something of `owner`, or of no one yet, isn't `user`'s.
fn is_anothers(owner: Option<&str>, user: Option<&str>) -> bool {
    owner.is_some() && owner != user
}

impl Kept {
    fn load(files: &Files) -> Self {
        files
            .load_kept()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn save(&self, files: &Files) -> bool {
        serde_json::to_string(self).is_ok_and(|text| files.save_kept(&text))
    }

    /// `user` is signed in now. What another account left isn't this one's.
    /// What happened signed out goes to whoever signs in, as everywhere in
    /// this crate.
    fn follow(&mut self, user: Option<&str>) {
        if is_anothers(self.user.as_deref(), user) {
            *self = Kept::default();
        }
        self.user = user.map(str::to_string);
    }

    /// Adds the entries that are the user's of [`Kept::follow`].
    fn add(&mut self, entries: Vec<Value>) {
        for entry in entries {
            let Ok(Held { user, entry }) = serde_json::from_value(entry) else {
                continue;
            };
            if is_anothers(user.as_deref(), self.user.as_deref()) {
                continue;
            }
            match entry {
                Entry::Collected(event) => self.waiting.push(event),
                Entry::Panel(Panel { at, action }) => {
                    self.tally.count(&action, at);
                    self.waiting.extend(detail(&action, at));
                }
            }
        }
        self.trim();
    }

    /// The oldest go, single screens and clicks before any other event: most
    /// installs don't send those, and a day offline has many.
    fn trim(&mut self) {
        let mut over = self.waiting.len().saturating_sub(MAX_WAITING);
        self.waiting.retain(|event| {
            let goes = over > 0 && event.minor;
            over -= usize::from(goes);
            !goes
        });
        self.waiting.drain(..over);
    }

    fn drafts(&self) -> Vec<Draft> {
        self.waiting
            .iter()
            .filter_map(|kept| {
                let name = EVENTS.iter().find(|name| **name == kept.event)?;
                Some(Draft {
                    name,
                    properties: kept.properties.clone(),
                    up: clock::up_at(kept.at),
                    minor: kept.minor,
                })
            })
            .collect()
    }
}

/// This run's events are kept in memory for [`collected`]. Nothing is read or
/// sent; only a panic leaves its line in the folder.
pub fn collect(options: Options) {
    clock::start();
    engine::collect(options);
}

/// What tells a repeated failure from a new one: `hydra_plugin.py` drops an
/// event whose `once` it saw already, since a failing request fails in every
/// run.
fn repeats(draft: &Draft) -> Option<String> {
    let text = |name: &str| draft.properties.get(name).and_then(Value::as_str);
    let code = text("error_code").unwrap_or_default();
    match draft.name {
        COMMAND_FAILED => Some(format!("{}:{code}", text("command").unwrap_or_default())),
        // offline, every request fails, each from a place of its own
        EXCEPTION if ErrorCode::names_connectivity(code) => Some(code.to_string()),
        EXCEPTION => {
            let place = draft.properties.get(EXCEPTION_LIST)?;
            let place = place.pointer("/0/value").and_then(Value::as_str)?;
            Some(format!("{place}:{code}"))
        }
        _ => None,
    }
}

const EXCEPTION_LIST: &str = "$exception_list";

/// The events of this run, for [`deliver`] in a later one.
pub fn collected() -> Vec<Value> {
    engine::take()
        .into_iter()
        .filter_map(|draft| {
            let once = repeats(&draft);
            let mut value = serde_json::to_value(Collected {
                event: draft.name.into(),
                at: clock::wall(draft.up),
                minor: draft.minor,
                properties: draft.properties,
            })
            .ok()?;
            if let Some(once) = once {
                value["once"] = json!(once);
            }
            Some(value)
        })
        .collect()
}

/// The id events are sent with, and `entries` are marked with: an id that
/// isn't a public one is no one's.
pub fn owner(id: Option<&str>) -> Option<&str> {
    id.filter(|id| event::is_public_id(id))
}

/// What [`deliver`] came to.
pub enum Delivered {
    /// The seconds to run again in though nothing new happens, if at all.
    Again(Option<u64>),
    /// Another run read the switch as off ([`forget`]) while this one waited
    /// for the settings: nothing was sent, and nothing is left.
    SwitchedOff,
    /// `entries` can't be stored, so nothing was sent.
    NotStored,
}

/// Sends `entries` (what [`collected`] gave and the panel's actions) as
/// `user`'s, and `daily` once a day. Blocks until it is done. `stored` is
/// given the seconds to run again in for a run that is cut off, once
/// `entries` are in the folder: they must not be handed over again. Until then
/// the caller keeps every other run from reading the switch; from then on
/// their file missing tells that one read it as off.
pub fn deliver(
    options: Options,
    user: Option<&str>,
    entries: Vec<Value>,
    daily: Event,
    stored: impl FnOnce(u64),
) -> Delivered {
    if !options.can_send() {
        return Delivered::Again(None);
    }
    clock::start();
    let user = owner(user);
    let files = Files::new(options.dir.clone());
    let debug = options.debug;
    let mut kept = if debug {
        Kept::default()
    } else {
        Kept::load(&files)
    };
    kept.follow(user);
    kept.add(entries);
    let now = clock::wall(clock::up_ms());
    if !kept.tally.is_empty() && (debug || kept.tally.due_in(now) == 0) {
        let summary = std::mem::take(&mut kept.tally).summary();
        kept.waiting.push(summary);
        kept.trim();
    }
    let retry = RETRY / MS_PER_SECOND;
    // before anything is sent: a run that is cut off loses nothing
    if !debug {
        if !kept.save(&files) {
            return Delivered::NotStored;
        }
        stored(retry);
    }
    let (name, properties) = daily.into_parts();
    let daily = Draft {
        name,
        properties,
        up: clock::up_ms(),
        minor: false,
    };
    let drafts = kept.drafts();
    let ran = engine::run(
        options,
        user,
        drafts,
        daily,
        // only `forget` deletes it meanwhile
        || !files.has_kept(),
        || {
            // the queue has them: a run that is cut off while it sends must
            // not leave them in both
            kept.waiting.clear();
            kept.save(&files);
        },
    );
    let Some(ran) = ran else {
        return Delivered::SwitchedOff;
    };
    if debug {
        return Delivered::Again(None);
    }
    if !ran.known || ran.left {
        return Delivered::Again(Some(retry));
    }
    let counts = ran.sends && !kept.tally.is_empty();
    Delivered::Again(counts.then(|| kept.tally.due_in(now).div_ceil(MS_PER_SECOND)))
}

/// Keeps `entries` for the next [`deliver`]: the plugin is unloading, and
/// `user` is signed in.
pub fn keep(dir: PathBuf, user: Option<&str>, entries: Vec<Value>) {
    let files = Files::new(dir);
    let mut kept = Kept::load(&files);
    kept.follow(owner(user));
    kept.add(entries);
    kept.save(&files);
}

/// The player switched it off: nothing stays. Waits for a [`deliver`] that is
/// sending; any other finds its file gone and sends nothing.
pub fn forget(dir: PathBuf) {
    let files = Files::new(dir);
    if files.exists() {
        let _held = files.lock();
        files.wipe();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const AT: i64 = 1_700_000_000_000;
    /// Long enough for a wipe that doesn't wait to be over.
    const WIPE_TIME: Duration = Duration::from_millis(100);

    fn panel(action: Value) -> Value {
        let mut entry = action;
        entry["at"] = json!(AT);
        json!({ "panel": entry })
    }

    #[test]
    fn the_panel_adds_up_to_one_summary() {
        let mut kept = Kept::default();
        kept.add(vec![
            panel(json!({ "kind": "screen", "name": "home" })),
            panel(json!({ "kind": "click", "screen": "home", "button": "recent_game" })),
            panel(json!({ "kind": "click", "screen": "home", "button": "recent_game" })),
            panel(json!({ "kind": "left", "name": "home", "seconds": 7 })),
            panel(json!({ "kind": "toast", "name": "save_restored" })),
        ]);
        let summary = kept.tally.summary();
        assert_eq!(
            Value::Object(summary.properties),
            json!({
                "screens": { "home": 1 },
                "screen_seconds": { "home": 7 },
                "clicks": { "home:recent_game": 2 },
                "toasts": { "save_restored": 1 },
                "duration_s": 7,
            })
        );
        assert_eq!(kept.tally.due_in(AT), PERIOD);
        assert_eq!(kept.tally.due_in(AT + PERIOD as i64), 0);
        // the clock was set back
        assert_eq!(kept.tally.due_in(AT - HOUR as i64), 0);
    }

    #[test]
    fn text_that_is_no_name_never_leaves() {
        let mut kept = Kept::default();
        kept.add(vec![
            panel(json!({ "kind": "screen", "name": "Hollow Knight" })),
            panel(json!({ "kind": "click", "screen": "home", "button": "/home/deck/x" })),
            json!({ "collected": {
                "event": "made_up", "at": AT, "properties": { "title": "Hollow Knight" }
            } }),
            json!("nonsense"),
        ]);
        let text = serde_json::to_string(&kept.tally).unwrap();
        assert!(text.contains("home:other") && !text.contains("Hollow") && !text.contains("deck"));
        let names: Vec<_> = kept.drafts().iter().map(|draft| draft.name).collect();
        assert_eq!(names, ["$screen", "ui_click"]);
        assert!(kept.drafts().iter().all(|draft| draft.minor));
    }

    #[test]
    fn another_account_starts_over() {
        let click = panel(json!({ "kind": "click", "screen": "home", "button": "back" }));
        let mut kept = Kept::default();
        kept.follow(None);
        kept.add(vec![click]);
        // signed out before: it goes to the first account
        kept.follow(Some("first"));
        assert!(!kept.tally.is_empty());
        kept.follow(Some("second"));
        assert!(kept.tally.is_empty() && kept.waiting.is_empty());
    }

    #[test]
    fn entries_of_another_account_are_dropped() {
        let of = |user: Value, button: &str| {
            let mut entry = panel(json!({ "kind": "click", "screen": "home", "button": button }));
            entry["user"] = user;
            entry
        };
        let added = json!({ "user": "first", "collected": {
            "event": "game_added", "at": AT, "properties": {}
        } });
        let mut kept = Kept::default();
        kept.follow(Some("second"));
        kept.add(vec![
            of(json!("first"), "sync_now"),
            of(json!(null), "recent_game"),
            of(json!("second"), "back"),
            added.clone(),
        ]);
        let clicks: Vec<_> = kept.tally.clicks.keys().cloned().collect();
        assert_eq!(clicks, ["home:back", "home:recent_game"]);
        assert!(kept.waiting.iter().all(|event| event.event == "ui_click"));
        // signed out by now: they stay the first account's
        kept.follow(None);
        kept.add(vec![added.clone()]);
        assert!(kept.waiting.is_empty());
        kept.follow(Some("first"));
        kept.add(vec![added]);
        assert_eq!(kept.waiting.len(), 1);
    }

    #[test]
    fn a_wipe_waits_for_a_send() {
        let dir = std::env::temp_dir().join(format!("hydra-analytics-{}", uuid::Uuid::new_v4()));
        let files = Files::new(dir.clone());
        assert!(files.save_kept("{}"));
        let held = files.lock().unwrap();
        let wipe = std::thread::spawn({
            let dir = dir.clone();
            move || forget(dir)
        });
        std::thread::sleep(WIPE_TIME);
        assert!(files.has_kept() && !wipe.is_finished());
        drop(held);
        wipe.join().unwrap();
        assert!(!dir.exists());
        std::fs::remove_file(dir.with_extension("lock")).unwrap();
    }

    #[test]
    fn the_newest_events_wait() {
        let mut kept = Kept::default();
        let event = |n: usize| {
            json!({ "collected": {
                "event": "game_added", "at": AT, "properties": { "n": n }
            } })
        };
        kept.add((0..MAX_WAITING + 5).map(event).collect());
        assert_eq!(kept.waiting.len(), MAX_WAITING);
        assert_eq!(kept.waiting[0].properties["n"], 5);
    }

    #[test]
    fn single_clicks_make_room_first() {
        let mut kept = Kept::default();
        let click = panel(json!({ "kind": "click", "screen": "home", "button": "back" }));
        kept.add(vec![json!({ "collected": {
            "event": "game_session", "at": AT, "properties": {}
        } })]);
        kept.add(vec![click; MAX_WAITING + 5]);
        assert_eq!(kept.waiting.len(), MAX_WAITING);
        assert_eq!(kept.waiting[0].event, "game_session");
    }

    #[test]
    fn a_time_before_this_boot_survives() {
        clock::start();
        for at in [1, AT, clock::wall(0) - 1, clock::wall(0) + 1] {
            assert_eq!(clock::wall(clock::up_at(at)), at);
        }
    }
}
